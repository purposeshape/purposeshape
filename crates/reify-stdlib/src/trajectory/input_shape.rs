//! `input_shape(profile, shaper)`: one composer, two entry points (PRD
//! `docs/prds/v0_3/trajectory-input-shaping.md` §5.3;
//! `docs/prds/v0_6/kinematics-typed-kinds-and-mechanism-record.md` C9).
//!
//! [`input_shape_value`] shapes a `Profile` `Value` with a `Shaper` `Value`.
//! The registered ComputeNode, `reify-eval`'s `input_shape_trampoline`, calls
//! it through the crate-root re-export. [`eval_input_shape`] is the entry the
//! `.ri` body reaches (through `input_shape_apply`), which is what an engine
//! with no compute trampolines runs.
//!
//! The shaper is parsed by [`super::shaper`]. [`build_train_for_shaper`] and
//! [`shaper_damping_ratio`] expose what that parser reads to
//! `reify-eval/src/trajectory_ops.rs`'s band-sweep robustness metric.

use std::ops::RangeInclusive;

use reify_core::DimensionVector;
use reify_ir::arg_acceptance::{
    ArgSpec, FieldRejection, acceleration_spec, angular_acceleration_spec, angular_velocity_spec,
    dimensionless_spec, force_spec, read_field, read_field_or_bare, torque_spec, velocity_spec,
};
use reify_ir::field_disposition::{AllowlistedField, FieldDispositionDeclaration};
use reify_ir::{PersistentMap, StructureInstanceData, Value};

use super::fault::TrajectoryInputFault;
use super::impulse_shaper::{ImpulseTrain, convolve_at};
use super::marshal::{
    read_real_list, value_to_mechanism_model, value_to_modal_model, value_to_multijoint_spline,
    waypoint_times,
};
use super::shaper::{Shaper, ShaperError};
use super::tots::{
    JointWaypoints, SqpConfig, TotsKind, TotsModel, TotsOutcome, TotsParams, solve_tots, tots_kind,
};

/// The impulse train of a `Shaper` `Value`: [`Shaper::from_value`], then its
/// [`train`](super::shaper::ImpulseShaper::train).
///
/// `reify-eval`'s band-sweep robustness metric
/// (`worst_case_residual_fraction`) evaluates this train at the ζ
/// [`shaper_damping_ratio`] reads. Both come from the one parser, so the train
/// is always swept at the very ζ it was built from.
pub fn build_train_for_shaper(shaper: &Value) -> Result<Option<ImpulseTrain>, ShaperError> {
    let Shaper::Impulse(shaper) = Shaper::from_value(shaper)?;
    Ok(Some(shaper.train()))
}

/// The design damping ratio ζ of a `Shaper` `Value`, or `Ok(None)` for a
/// `CascadedShaper`, which has no ζ of its own.
pub fn shaper_damping_ratio(shaper: &Value) -> Result<Option<f64>, ShaperError> {
    let Shaper::Impulse(shaper) = Shaper::from_value(shaper)?;
    Ok(shaper.damping_ratio())
}

/// The dimension each TOTS limit is declared in, for one joint kind.
struct TotsLimitSpecs {
    velocity: ArgSpec,
    acceleration: ArgSpec,
    force: ArgSpec,
}

fn tots_limit_specs(kind: TotsKind) -> TotsLimitSpecs {
    match kind {
        TotsKind::Linear => TotsLimitSpecs {
            velocity: velocity_spec(),
            acceleration: acceleration_spec(),
            force: force_spec(),
        },
        TotsKind::Revolute => TotsLimitSpecs {
            velocity: angular_velocity_spec(),
            acceleration: angular_acceleration_spec(),
            force: torque_spec(),
        },
    }
}

/// One resolved `actuator_limits` entry: the force (or torque) bound of the
/// profile joint whose index is `joint`.
struct ActuatorLimit {
    joint: f64,
    max_force: f64,
}

/// The solver-parameterising fields of a TOTS-family shaper, read by
/// [`read_tots_shaper`].
pub(super) struct TotsShaperParams {
    pub(super) vel_limit: f64,
    pub(super) acc_limit: f64,
    pub(super) vib_tol: f64,
    pub(super) max_iters: usize,
    pub(super) tol: f64,
    actuator_limits: Vec<ActuatorLimit>,
}

impl TotsShaperParams {
    /// The force bound of profile joint `joint`: the `max_force` of the
    /// actuator limit whose `joint` index is `joint`, or `None` when no limit
    /// covers it — a joint that must not be solved, never one solved against a
    /// substituted bound.
    pub(super) fn max_force(&self, joint: usize) -> Option<f64> {
        self.actuator_limits
            .iter()
            .find(|limit| limit.joint == joint as f64)
            .map(|limit| limit.max_force)
    }
}

/// The ONE reader of a TOTS-family shaper's parameters.
///
/// `kind` selects the dimension of the three limits (m·s⁻¹ / m·s⁻² / N for
/// [`TotsKind::Linear`], rad·s⁻¹ / rad·s⁻² / N·m for [`TotsKind::Revolute`]);
/// `vibration_tolerance`, `max_iters`, `tol` and each limit's `joint` index
/// are dimensionless. A field absent or unresolved reads its default
/// (velocity 100, acceleration 1000, vibration tolerance 0.02, 100
/// iterations, tolerance 1e-6); an `actuator_limits` entry with an unresolved
/// field covers no joint. `Err` names the first present field its declared
/// dimension refuses, on the shaper or on one of its actuator limits.
///
/// The two kinematic limits still also take the legacy bare (SI) spelling,
/// through α's transitional `read_field_or_bare`:
/// `examples/trajectory/printer_print_envelope.ri` keeps `velocity_limit:
/// 300.0` / `acceleration_limit: 5000.0` bare by Leo's esc-5758-4 ruling until
/// #5847 dimensions them together with that file's waypoints (alone, the
/// dimensioned spelling makes its TOTS solve infeasible). A limit of the wrong
/// dimension is refused either way.
pub(super) fn read_tots_shaper(
    shaper: &StructureInstanceData,
    kind: TotsKind,
) -> Result<TotsShaperParams, FieldRejection> {
    let specs = tots_limit_specs(kind);
    let ratio = dimensionless_spec();
    Ok(TotsShaperParams {
        vel_limit: read_field_or_bare(shaper, "velocity_limit", &specs.velocity)?
            .unwrap_or(100.0),
        acc_limit: read_field_or_bare(shaper, "acceleration_limit", &specs.acceleration)?
            .unwrap_or(1000.0),
        vib_tol: read_field(shaper, "vibration_tolerance", &ratio)?.unwrap_or(0.02),
        max_iters: read_field(shaper, "max_iters", &ratio)?.unwrap_or(100.0) as usize,
        tol: read_field(shaper, "tol", &ratio)?.unwrap_or(1e-6),
        actuator_limits: read_actuator_limits(shaper, &specs.force)?,
    })
}

/// Every `actuator_limits` entry whose `joint` and `max_force` (read against
/// `force`) both resolve.
fn read_actuator_limits(
    shaper: &StructureInstanceData,
    force: &ArgSpec,
) -> Result<Vec<ActuatorLimit>, FieldRejection> {
    let Some(Value::List(entries)) = shaper.fields.get("actuator_limits") else {
        return Ok(Vec::new());
    };
    let mut limits = Vec::with_capacity(entries.len());
    for entry in entries {
        let Value::StructureInstance(limit) = entry else {
            continue;
        };
        let joint = read_field(limit, "joint", &dimensionless_spec())?;
        let max_force = read_field(limit, "max_force", force)?;
        if let (Some(joint), Some(max_force)) = (joint, max_force) {
            limits.push(ActuatorLimit { joint, max_force });
        }
    }
    Ok(limits)
}

/// Per-original-knot-interval oversample factor for the impulse arm's shaped
/// command grid — resolves the command curvature when the shaped waypoints are
/// re-fit to a spline downstream.
const SAMPLES_PER_KNOT_INTERVAL: usize = 16;
/// Per-shaper-delay oversample factor — resolves the shaper's impulse steps (the
/// breakpoints the convolution introduces at `knot + tᵢ`), so the Δ-extended
/// command re-fits faithfully (this is what lets the ≥40 dB cancellation survive
/// the round-trip through the downstream simulator's spline re-marshal).
const SAMPLES_PER_SHAPER_DELAY: usize = 8;
/// Upper bound on the shaped grid size — a backstop against a pathological
/// duration / Δ ratio producing an unbounded waypoint count.
const MAX_SHAPED_SAMPLES: usize = 1024;

/// Compose `input_shape(profile, shaper)` at the `Value` layer — the deferred ζ
/// REAL command-waveform shaping (impulse arm; PRD §5.3). `reify-eval`'s
/// `input_shape_trampoline` calls this through the crate-root re-export (mirroring
/// the `build_train_for_shaper` boundary).
///
/// Both arms keep the input's time origin: the shaped profile's first waypoint
/// sits at the input's first waypoint time.
///
/// **Impulse arm** (ZV / ZVD / EI / Cascaded): build the shaper's
/// [`ImpulseTrain`](super::impulse_shaper::ImpulseTrain), marshal the profile
/// command to a
/// [`MultiJointSpline`](super::spline::MultiJointSpline)
/// ([`value_to_multijoint_spline`]), then resample the
/// convolved command `f_shaped(t) = Σ Aᵢ·command(t − tᵢ)` ([`convolve_at`]) on a
/// uniform grid over the Δ-extended domain `[start, end + trailing_time]` of the
/// input's own time axis.
/// The result is a fresh `PiecewisePolynomialProfile` whose `waypoints` carry the
/// shaped command while **every other field** (`mechanism` / `boundary` /
/// `spline_kind`) is preserved verbatim.
///
/// **TOTS FAMILY arm** (`TOTSShaper` / `RevoluteTOTSShaper`, one per joint
/// kind — decided by `tots::tots_kind`, the single source of truth):
/// Marshal the profile's waypoints into a per-joint point-to-point spec
/// ([`JointWaypoints`] — `start` / `interior…` / `end`), the shaper's
/// `velocity_limit` / `acceleration_limit` and each joint's `actuator_limits`
/// force bound into the per-joint constraints (all read by
/// `read_tots_shaper` in the joint kind's dimensions), its
/// `vibration_tolerance` into `vib_tol`, its `modes` into a
/// [`ModalModel`](super::simulate::ModalModel) ([`value_to_modal_model`]), and its `max_iters` / `tol` into the
/// [`SqpConfig`]; seed `t_initial` from the input profile's own duration (the
/// un-optimised baseline). Run the time-optimal SQP loop ([`solve_tots`]) and
/// re-emit the optimised `[start, interior…, end]` per joint at the input's
/// first waypoint time plus uniform fractions of the solved `T` (mirroring
/// `tots::build_spline`'s knot layout), again
/// preserving every non-`waypoints` field — so the move is genuinely *re-timed*,
/// never an echo. `ConstraintInfeasible` ⇒ no feasible shaped profile exists ⇒
/// `Undef`; `Converged` / `NonConvergence` (best-feasible iterate) ⇒ the re-timed
/// `Profile`.
///
/// `Err` is a [`TrajectoryInputFault`]: a present field (on the shaper, an
/// actuator limit, or a waypoint's `t`) its declared dimension refuses, a
/// malformed shaper (a declared field missing, a structure that is not a
/// shaper), a TOTS-arm profile joint no actuator limit covers, or a TOTS-arm
/// shaper mode whose joint participation does not have one entry per
/// mechanism DOF (a per-node `modal_analysis` shape, or an unreadable one).
/// As in `trampoline::simulate_trajectory_value`, the TOTS arm checks the participation
/// before it reads the profile's waypoints, so a degenerate profile with an
/// incompatible modal is refused too, never mapped to `Undef`.
/// Returns [`Value::Undef`]
/// for: a non-`StructureInstance` profile or shaper; an impulse shaper with an
/// unresolved (`Undef`) field; an impulse-arm profile that
/// does not marshal to a spline, or a TOTS-arm profile with `< 2` /
/// inconsistent waypoints; or a TOTS-family shaper whose problem is
/// `ConstraintInfeasible`.
///
/// New waypoints reuse the input waypoints' registered `type_id` / `type_name` /
/// `version` so the shaped profile binds like the original; per-waypoint
/// `vels` / `accels` are emitted as `Option(None)` (the cubic re-fit ignores
/// them — a quintic round-trip would additionally need the convolved derivative
/// commands, out of scope for the impulse arm's cubic acceptance path).
pub fn input_shape_value(profile: &Value, shaper: &Value) -> Result<Value, TrajectoryInputFault> {
    // Both args must be StructureInstances (the bad-args convention).
    let Value::StructureInstance(profile_data) = profile else {
        return Ok(Value::Undef);
    };
    let Value::StructureInstance(shaper_data) = shaper else {
        return Ok(Value::Undef);
    };

    // ── TOTS FAMILY arm — dispatch BEFORE the impulse-train path ────────────
    // Real command re-timing (κ → π):
    // infeasible ⇒ Undef, Converged / NonConvergence ⇒ the re-timed Profile.
    //
    // The family has two members, one per joint kind (`TOTSShaper` /
    // `RevoluteTOTSShaper`); the kind selects the dimension each limit is read
    // in.
    if let Some(kind) = tots_kind(&shaper_data.type_name) {
        return input_shape_tots(profile_data, shaper, kind);
    }

    let shaper = match Shaper::from_value(shaper) {
        Ok(shaper) => shaper,
        Err(ShaperError::Unresolved { .. }) => return Ok(Value::Undef),
        Err(ShaperError::Rejected(rejection)) => return Err(rejection.into()),
        Err(error) => return Err(TrajectoryInputFault::Malformed(error)),
    };
    let Shaper::Impulse(shaper) = shaper;
    let train = shaper.train();
    // Marshal the profile command; an unmarshallable profile cannot be shaped.
    let Some(spline) = value_to_multijoint_spline(profile)? else {
        return Ok(Value::Undef);
    };

    let domain = spline.domain();
    let t_start = *domain.start();
    let duration = spline.duration();
    let delta = train.trailing_time();
    let span = duration + delta;
    let n_joints = spline.eval(t_start).len();

    // Uniform resample spacing fine enough to resolve BOTH the command curvature
    // (oversample the input knot intervals) and the shaper steps (oversample Δ).
    let n_in = match profile_data.fields.get(&"waypoints".to_string()) {
        Some(Value::List(wps)) => wps.len().max(2),
        _ => 2,
    };
    let dt_curv = duration / ((n_in - 1) * SAMPLES_PER_KNOT_INTERVAL) as f64;
    let dt = if delta > 0.0 {
        dt_curv.min(delta / SAMPLES_PER_SHAPER_DELAY as f64)
    } else {
        dt_curv
    };
    let n_intervals = if dt > 0.0 && dt.is_finite() {
        ((span / dt).ceil() as usize).clamp(1, MAX_SHAPED_SAMPLES - 1)
    } else {
        1
    };
    let n_out = n_intervals + 1;
    let step = span / n_intervals as f64;

    let waypoint = waypoint_template(profile_data);

    let mut new_waypoints = Vec::with_capacity(n_out);
    for i in 0..n_out {
        let t = t_start + (i as f64) * step;
        let values: Vec<Value> = (0..n_joints)
            .map(|j| {
                Value::Real(convolve_at(
                    &train,
                    &|tau: f64| spline.eval(tau)[j],
                    &domain,
                    t,
                ))
            })
            .collect();
        let fields: PersistentMap<String, Value> = [
            (
                "t".to_string(),
                Value::Scalar {
                    si_value: t,
                    dimension: DimensionVector::TIME,
                },
            ),
            ("values".to_string(), Value::List(values)),
            ("vels".to_string(), Value::Option(None)),
            ("accels".to_string(), Value::Option(None)),
        ]
        .into_iter()
        .collect();
        new_waypoints.push(Value::StructureInstance(Box::new(StructureInstanceData {
            fields,
            ..waypoint.clone()
        })));
    }

    // Preserve every profile field; replace only `waypoints`.
    let new_fields = profile_data
        .fields
        .insert_functional("waypoints".to_string(), Value::List(new_waypoints));
    Ok(Value::StructureInstance(Box::new(StructureInstanceData {
        type_id: profile_data.type_id,
        type_name: profile_data.type_name.clone(),
        version: profile_data.version,
        fields: new_fields,
    })))
}

/// The identity a shaped profile's waypoints carry, with empty fields: the
/// input waypoints' own, so the shaped waypoints bind like the originals, or a
/// registry-free `Waypoint` when the input shape is unavailable.
fn waypoint_template(profile_data: &StructureInstanceData) -> StructureInstanceData {
    match profile_data.fields.get(&"waypoints".to_string()) {
        Some(Value::List(wps)) => match wps.first() {
            Some(Value::StructureInstance(d)) => StructureInstanceData {
                type_id: d.type_id,
                type_name: d.type_name.clone(),
                version: d.version,
                fields: PersistentMap::new(),
            },
            _ => StructureInstanceData::registry_free("Waypoint", PersistentMap::new()),
        },
        _ => StructureInstanceData::registry_free("Waypoint", PersistentMap::new()),
    }
}

/// A profile's per-joint TOTS spec and its time domain `[first.t, last.t]`.
type ProfileJointWaypoints = (Vec<JointWaypoints>, RangeInclusive<f64>);

/// Marshal a `PiecewisePolynomialProfile`'s waypoints into the per-joint TOTS
/// point-to-point spec ([`JointWaypoints`]) plus the profile's time domain
/// `[first.t, last.t]`. Its span is the un-optimised `t_initial` seed; its
/// start is the time origin the re-timed profile keeps.
///
/// Per joint `j`: `start = wp[0].values[j]`, `end = wp[last].values[j]`,
/// `interior = [wp[1..last].values[j]]` (the optimisable waypoints). The
/// shaper's `vel_limit` / `acc_limit` apply uniformly to every joint; the force
/// bound is joint `j`'s own actuator limit ([`TotsShaperParams::max_force`]).
///
/// `Err` names a waypoint `t` that is present but not a TIME
/// ([`waypoint_times`]), or the first joint no actuator limit covers.
/// `Ok(None)` (never a panic) for `< 2` waypoints, a non-`List` `waypoints`
/// field, a non-`StructureInstance` waypoint, an unresolved `t` or non-numeric
/// `values`, an empty or inconsistent joint count, or a non-positive duration.
fn profile_to_joint_waypoints(
    profile_data: &StructureInstanceData,
    shaper: &TotsShaperParams,
) -> Result<Option<ProfileJointWaypoints>, TrajectoryInputFault> {
    let Some(Value::List(wps)) = profile_data.fields.get("waypoints") else {
        return Ok(None);
    };
    let Some(ts) = waypoint_times(wps)? else {
        return Ok(None);
    };
    let Some((vals, domain)) = waypoint_values(wps, &ts) else {
        return Ok(None);
    };
    let n_wp = vals.len();
    let joints = (0..vals[0].len())
        .map(|j| {
            Ok(JointWaypoints {
                start: vals[0][j],
                interior: (1..n_wp - 1).map(|i| vals[i][j]).collect(),
                end: vals[n_wp - 1][j],
                vel_limit: shaper.vel_limit,
                acc_limit: shaper.acc_limit,
                max_force: shaper
                    .max_force(j)
                    .ok_or(TrajectoryInputFault::UncoveredJoint(j))?,
            })
        })
        .collect::<Result<Vec<_>, TrajectoryInputFault>>()?;
    Ok(Some((joints, domain)))
}

/// Every waypoint's `values` as `[waypoint][joint]`, with the time domain
/// `[ts[0], ts[last]]`, once the waypoint times `ts` are read. `None` for
/// `< 2` waypoints, a non-`StructureInstance` waypoint, non-numeric
/// `values`, an empty or inconsistent joint count, or a non-positive /
/// non-finite duration.
fn waypoint_values(wps: &[Value], ts: &[f64]) -> Option<(Vec<Vec<f64>>, RangeInclusive<f64>)> {
    if wps.len() < 2 {
        return None;
    }

    let mut vals: Vec<Vec<f64>> = Vec::with_capacity(wps.len()); // [waypoint][joint]
    for wp in wps {
        let Value::StructureInstance(d) = wp else {
            return None;
        };
        vals.push(read_real_list(d.fields.get(&"values".to_string())?)?);
    }

    let n_joints = vals[0].len();
    if n_joints == 0 || vals.iter().any(|v| v.len() != n_joints) {
        return None;
    }
    let domain = ts[0]..=ts[ts.len() - 1];
    let duration = domain.end() - domain.start();
    // Reject a non-positive, NaN, or infinite baseline duration (`!is_finite()`
    // catches NaN/±inf; `<= 0.0` catches a zero/reversed knot span).
    if duration <= 0.0 || !duration.is_finite() {
        return None;
    }
    Some((vals, domain))
}

/// The TOTS-family arm (`TOTSShaper` / `RevoluteTOTSShaper`, per
/// [`super::tots::tots_kind`]) of [`input_shape_value`] for a shaper of joint
/// kind `kind`: marshal the profile + shaper into the [`solve_tots`] inputs, run
/// the time-optimal SQP loop, and re-emit the optimised command as a re-timed
/// `Profile` (or [`Value::Undef`] when the problem is infeasible / the profile
/// cannot be marshalled). See [`input_shape_value`]'s docs for the full
/// contract.
fn input_shape_tots(
    profile_data: &StructureInstanceData,
    shaper: &Value,
    kind: TotsKind,
) -> Result<Value, TrajectoryInputFault> {
    let Value::StructureInstance(shaper_data) = shaper else {
        // Unreachable: the caller dispatches here only for a StructureInstance.
        return Ok(Value::Undef);
    };
    let shaper_params = read_tots_shaper(shaper_data, kind)?;

    // Modal model from the shaper's `modes` (value_to_modal_model reads the
    // `modes` field — shared with ModalResult); mechanism from the profile's
    // `mechanism` placeholder field (single-link unit-mass fallback).
    let modal = value_to_modal_model(shaper);
    let fallback_mech = Value::Real(0.0);
    let mech_value = profile_data
        .fields
        .get(&"mechanism".to_string())
        .unwrap_or(&fallback_mech);
    let (mechanism, effector_locations) = value_to_mechanism_model(mech_value, modal.modes.len());
    // The solve simulates through the same forcing as `simulate_trajectory`,
    // so the validating constructor refuses the same participation mismatch.
    // As there, it runs before the profile's waypoints are read, so a
    // degenerate profile cannot hide the mismatch behind an Undef.
    let model = TotsModel::new(mechanism, modal, effector_locations)?;

    // Profile waypoints → per-joint P2P spec + time domain (its span is the
    // un-optimised baseline duration).
    let Some((joints, domain)) = profile_to_joint_waypoints(profile_data, &shaper_params)? else {
        return Ok(Value::Undef);
    };

    let params = TotsParams {
        joints,
        t_initial: domain.end() - domain.start(),
        vib_tol: shaper_params.vib_tol,
        n_grid: 30,
    };
    let config = SqpConfig {
        max_iters: shaper_params.max_iters,
        tol: shaper_params.tol,
        ..Default::default()
    };

    let result = solve_tots(params, &model, &config);
    Ok(match result.outcome {
        // No feasible shaped profile exists (E_TrajectoryConstraintInfeasible).
        TotsOutcome::ConstraintInfeasible => Value::Undef,
        // Converged, or the solver's best-feasible iterate
        // (W_TrajectorySolverNonConvergence) — both are valid shaped profiles.
        TotsOutcome::Converged | TotsOutcome::NonConvergence => {
            tots_result_to_profile(profile_data, *domain.start(), &result.params)
        }
    })
}

/// Build the re-timed `PiecewisePolynomialProfile` `Value` from a solved
/// [`TotsParams`]: one waypoint per TOTS knot (`t_start` plus uniform fractions
/// of the optimised `T`, mirroring `tots::build_spline`'s knot layout) carrying
/// the optimised `[start, interior…, end]` per joint. Every non-`waypoints`
/// field of the input profile is preserved verbatim — only the command is
/// re-timed — and the new waypoints reuse the input waypoints' registered
/// identity (sentinel fallback), exactly like the impulse arm.
fn tots_result_to_profile(
    profile_data: &StructureInstanceData,
    t_start: f64,
    params: &TotsParams,
) -> Value {
    let t = params.t_initial;
    let n_int = params.joints.first().map(|j| j.interior.len()).unwrap_or(0);
    let n_knots = n_int + 2;

    // Per-joint knot values: [start, interior…, end].
    let knot_values: Vec<Vec<f64>> = params
        .joints
        .iter()
        .map(|j| {
            let mut v = Vec::with_capacity(n_knots);
            v.push(j.start);
            v.extend_from_slice(&j.interior);
            v.push(j.end);
            v
        })
        .collect();

    let waypoint = waypoint_template(profile_data);

    let mut new_waypoints = Vec::with_capacity(n_knots);
    for i in 0..n_knots {
        let ti = t_start + i as f64 / (n_knots - 1) as f64 * t;
        let values: Vec<Value> = knot_values.iter().map(|kv| Value::Real(kv[i])).collect();
        let fields: PersistentMap<String, Value> = [
            (
                "t".to_string(),
                Value::Scalar {
                    si_value: ti,
                    dimension: DimensionVector::TIME,
                },
            ),
            ("values".to_string(), Value::List(values)),
            ("vels".to_string(), Value::Option(None)),
            ("accels".to_string(), Value::Option(None)),
        ]
        .into_iter()
        .collect();
        new_waypoints.push(Value::StructureInstance(Box::new(StructureInstanceData {
            fields,
            ..waypoint.clone()
        })));
    }

    // Preserve every profile field; replace only `waypoints`.
    let new_fields = profile_data
        .fields
        .insert_functional("waypoints".to_string(), Value::List(new_waypoints));
    Value::StructureInstance(Box::new(StructureInstanceData {
        type_id: profile_data.type_id,
        type_name: profile_data.type_name.clone(),
        version: profile_data.version,
        fields: new_fields,
    }))
}

/// Evaluate `input_shape(profile, shaper)` at the value-eval boundary (both the
/// `input_shape` and `input_shape_apply` names; see
/// [`crate::trajectory::eval_trajectory`]): [`input_shape_value`], or
/// [`Value::Undef`] for any arity but two. A
/// [`TrajectoryInputFault`] is `Undef` here because the value-eval path has no
/// diagnostic channel for it until #8851; the registered ComputeNode names it.
pub(crate) fn eval_input_shape(args: &[Value]) -> Value {
    let [profile, shaper] = args else {
        return Value::Undef;
    };
    input_shape_value(profile, shaper).unwrap_or(Value::Undef)
}

/// INV-PD-2's C1′ declaration for the `PiecewisePolynomialProfile` the
/// `input_shape` builtin (`input_shape_apply` → [`eval_input_shape`]) builds
/// when the `trajectory::input_shape` compute target is not dispatched.
/// `waypoints` is the shaped command's samples; `mechanism`, `boundary` and
/// `spline_kind` are echoes of the caller's profile, preserved verbatim.
#[rustfmt::skip]
#[cfg_attr(not(test), expect(dead_code, reason = "gate-only (D2): read by its partition test and the PVAC gate, never by production code"))]
// G-allow: gate-only declaration (D2), consumed by trajectory::input_shape's input_shape_fallback_declaration_holds via disposition_test_support::assert_builtin_declaration_holds and by the PVAC gate
pub(crate) const INPUT_SHAPE_PIECEWISE_POLYNOMIAL_PROFILE_DISPOSITIONS: FieldDispositionDeclaration = FieldDispositionDeclaration {
    producer: "input_shape",
    structure: "PiecewisePolynomialProfile",
    populated: &[
        "mechanism",
        "waypoints",
        "boundary",
        "spline_kind",
    ],
    degraded: &[],
    allowlisted: &[],
};

/// INV-PD-2's C1′ declaration for each shaped `Waypoint` the `input_shape`
/// builtin builds: `t` is the sample time and `values` the shaped per-joint
/// command there. `vels` and `accels` are written as `none`, which is wrong for
/// a `QuinticSpline` profile; #12265 owns that, here and for the compute
/// target's declaration (`reify-eval`'s
/// `TRAJECTORY_INPUT_SHAPE_WAYPOINT_DISPOSITIONS`).
#[rustfmt::skip]
#[cfg_attr(not(test), expect(dead_code, reason = "gate-only (D2): read by its partition test and the PVAC gate, never by production code"))]
// G-allow: gate-only declaration (D2), consumed by trajectory::input_shape's input_shape_fallback_declaration_holds via disposition_test_support::assert_builtin_declaration_holds and by the PVAC gate
pub(crate) const INPUT_SHAPE_WAYPOINT_DISPOSITIONS: FieldDispositionDeclaration = FieldDispositionDeclaration {
    producer: "input_shape",
    structure: "Waypoint",
    populated: &[
        "t",
        "values",
    ],
    degraded: &[],
    allowlisted: &[
        AllowlistedField { field: "vels", owner: 12265 },
        AllowlistedField { field: "accels", owner: 12265 },
    ],
};

#[cfg(test)]
mod tests;
