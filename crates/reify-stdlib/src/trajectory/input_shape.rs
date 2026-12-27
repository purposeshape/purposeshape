//! `input_shape(profile, shaper)` dispatcher + Profile/Shaper `Value`
//! marshalling for the trajectory stdlib module (PRD
//! `docs/prds/v0_3/trajectory-input-shaping.md` §5.3, §11 Phase 2 task ζ,
//! Phase 4 task λ).
//!
//! Two pieces live here:
//!
//! 1. [`build_train_for_shaper`] — the marshalling boundary that reads a
//!    `Shaper` [`Value::StructureInstance`] (ZVShaper / ZVDShaper / EIShaper /
//!    CascadedShaper) and constructs the corresponding
//!    [`super::impulse_shaper::ImpulseTrain`]. This is where the Hz→rad/s
//!    conversion (`ω_n = 2π·f`) happens — the pure `impulse_shaper` math is
//!    entirely in angular frequency (rad/s). Exposed (via the `reify_stdlib`
//!    re-export) so the engine-side band-sweep robustness metric in
//!    `reify-eval/src/trajectory_ops.rs` can reuse it.
//!
//! 2. [`eval_input_shape`] — the thin `eval_trajectory` dispatch arm that maps
//!    `(profile, shaper)` `Value` arguments to the shaped `Profile`, mirroring
//!    the `gcode_import` precedent (arity / `StructureInstance` arg-reading,
//!    bad-args → [`Value::Undef`]). Full command-waveform resampling to new
//!    waypoints is deferred to task θ; ζ returns a registry-free shaped-Profile
//!    stand-in that echoes the input profile (a valid `Shaper` is still
//!    required — an unrecognised shaper ⇒ `Value::Undef`).
//!
//!    The dispatcher checks for a TOTS-family shaper (`TOTSShaper` /
//!    `RevoluteTOTSShaper`, one per joint kind — membership is decided by
//!    [`super::tots::tots_kind`], the single source of truth)
//!    BEFORE the impulse-train path (λ): when the shaper is one of those, it
//!    runs the real SQP loop
//!    ([`super::tots::solve_tots`], which calls `simulate_trajectory_core` +
//!    `inverse_dynamics_open_chain` per iteration) on a canonical single-DOF
//!    point-to-point stand-in parameterised by [`read_tots_shaper`], the one
//!    reader of a TOTS shaper's limits (also used by
//!    `trampoline::input_shape_value`). `ConstraintInfeasible` →
//!    `Value::Undef`; `Converged` / `NonConvergence` → profile echo (identical
//!    to the impulse arms). Full profile-waypoint / modes Value marshalling is
//!    θ-deferred.

use std::f64::consts::PI;

use reify_ir::arg_acceptance::{
    ArgSpec, FieldAcceptance, FieldRejection, acceleration_spec, accept_field,
    angular_acceleration_spec, angular_velocity_spec, dimensionless_spec, force_spec,
    frequency_spec, read_field, read_field_or_bare, torque_spec, velocity_spec,
};
use reify_ir::field_disposition::{AllowlistedField, FieldDispositionDeclaration};
use reify_ir::{StructureInstanceData, Value};

use super::impulse_shaper::ImpulseTrain;
use super::simulate::{EffectorLocation, MechanismModel, ModeDesc, ModalModel};
use super::simulate::LinkDesc;
use super::tots::{
    JointWaypoints, SqpConfig, TotsKind, TotsModel, TotsOutcome, TotsParams, solve_tots, tots_kind,
};
use crate::dynamics::spatial::{Frame3, SpatialTransform6, SpatialVector6};

/// The design damping ratio ζ of a `Shaper` `Value` — its `damping_ratio` field,
/// a dimensionless ratio. `Err` names a present `damping_ratio` that is not a
/// ratio.
///
/// A declared default applies only to an ABSENT field (reify-ir's
/// `FieldAcceptance` contract: `Absent` falls back to a declared default,
/// `Undefined` degrades). Only `ZVShaper` declares one — `damping_ratio : Real
/// = 0.0` in `trajectory.ri` — so its absent field reads 0. Every other case
/// with no ratio to read is `Ok(None)`: an unresolved (`Undef`) field on any
/// type, an absent field on a type that requires it (`ZVDShaper`, `EIShaper`),
/// a type that declares no ζ (`CascadedShaper`), and a non-`StructureInstance`.
///
/// This is the **single source of truth** for a shaper's ζ. `build_train_for_shaper`
/// constructs each impulse train with it, and `reify-eval`'s band-sweep robustness
/// metric (`worst_case_residual_fraction`) evaluates the residual with the same
/// value (via the `reify_stdlib::shaper_damping_ratio` re-export) — so the train is
/// always swept at the very ζ it was built from, and the reading contract cannot
/// drift between the two call sites.
pub fn shaper_damping_ratio(shaper: &Value) -> Result<Option<f64>, FieldRejection> {
    let Value::StructureInstance(data) = shaper else {
        return Ok(None);
    };
    let spec = dimensionless_spec();
    if matches!(
        accept_field(data, "damping_ratio", &spec),
        FieldAcceptance::Absent
    ) {
        return Ok(match data.type_name.as_str() {
            "ZVShaper" => Some(0.0),
            _ => None,
        });
    }
    read_field(data, "damping_ratio", &spec)
}

/// `ω_n = 2π·f` (rad/s) of an impulse shaper's `target_frequency` `f`, a
/// FREQUENCY in Hz. `Ok(None)` when the field is absent or unresolved: every
/// impulse shaper declares it required, so there is no default to read.
///
/// This is a **D4 rad/cycle crossing**: 2π rad·cycle⁻¹ is its own crossing
/// class in the angle-dimension doctrine, distinct from the η = 1 rad
/// SI-coherence identity. The typed layer forces the distinction (FREQUENCY ≠
/// ANGULAR_VELOCITY as `DimensionVector`s) and `frequency_spec` refuses the
/// other one here, so the `f64` returned is the only place the type
/// distinction is dropped. The inverse crossing is
/// `modal::free_vibration::eigenvalue_to_frequency_hz`. See
/// `docs/prds/v0_6/angle-dimension-completion.md` D4 (#6184).
fn natural_frequency_rad_s(data: &StructureInstanceData) -> Result<Option<f64>, FieldRejection> {
    Ok(read_field(data, "target_frequency", &frequency_spec())?.map(|hz| 2.0 * PI * hz))
}

/// The `(ω_n, ζ)` design pair every impulse shaper (ZV, ZVD, EI) is built
/// from: [`natural_frequency_rad_s`] and [`shaper_damping_ratio`].
///
/// Reads BOTH fields before checking that either is present, so a refusal of
/// `damping_ratio` outranks an unresolved `target_frequency`. This is the one
/// place [`build_train_for_shaper`]'s read-all-then-check-presence policy is
/// applied to the pair; `Ok(None)` when either is absent or unresolved.
fn impulse_design(
    shaper: &Value,
    data: &StructureInstanceData,
) -> Result<Option<(f64, f64)>, FieldRejection> {
    let omega = natural_frequency_rad_s(data)?;
    let zeta = shaper_damping_ratio(shaper)?;
    Ok(omega.zip(zeta))
}

/// Build the [`ImpulseTrain`] for a `Shaper` `Value::StructureInstance`.
///
/// Dispatches on the structure `type_name` (the eval path has no
/// `StructureRegistry`, so the nominal tag is read directly):
///
/// - `ZVShaper`  → [`ImpulseTrain::zv`]`(2π·f, ζ)` — ζ reads 0 (ZVShaper's
///   declared `.ri` default) when the `damping_ratio` field is absent, but an
///   unresolved one builds no train.
/// - `ZVDShaper` → [`ImpulseTrain::zvd`]`(2π·f, ζ)`.
/// - `EIShaper`  → [`ImpulseTrain::ei`]`(2π·f, ζ, v_tol)`.
/// - `CascadedShaper` → recurse over the `shapers` `List<Shaper>`, build each
///   child train and fold via [`ImpulseTrain::cascade`]. **Every child must
///   resolve**: a single unrecognised child fails the whole cascade
///   (`Ok(None)`, surfacing as `Value::Undef`) rather than being silently
///   dropped — silently weakening a requested shaper would be a robustness
///   hazard on a safety-relevant signal. An empty / missing list is the
///   identity unit-impulse train (a no-op shaping, per `CascadedShaper.ri`).
///
/// Every field is read in its declared dimension ([`natural_frequency_rad_s`]
/// for `target_frequency`, a dimensionless ratio for `damping_ratio` and
/// `vibration_tolerance`), and a present one its dimension refuses is the
/// `Err` — a child's refusal included. A required field that is absent or
/// unresolved builds no train (`Ok(None)`); ZVShaper's absent `damping_ratio`
/// reads its declared 0 ([`shaper_damping_ratio`]). Every field of an arm is
/// read before presence is checked, so a refusal outranks an unresolved
/// sibling: the loud fault wins.
///
/// Returns `Ok(None)` for a non-`StructureInstance` argument, an
/// unrecognised `type_name`, or a required field absent or unresolved. `pub`
/// (re-exported at the crate root as `reify_stdlib::build_train_for_shaper`)
/// so `reify-eval/src/trajectory_ops.rs` can reach it across the crate
/// boundary.
pub fn build_train_for_shaper(shaper: &Value) -> Result<Option<ImpulseTrain>, FieldRejection> {
    let Value::StructureInstance(data) = shaper else {
        return Ok(None);
    };

    let train = match data.type_name.as_str() {
        "ZVShaper" => {
            let Some((omega, zeta)) = impulse_design(shaper, data)? else {
                return Ok(None);
            };
            ImpulseTrain::zv(omega, zeta)
        }
        "ZVDShaper" => {
            let Some((omega, zeta)) = impulse_design(shaper, data)? else {
                return Ok(None);
            };
            ImpulseTrain::zvd(omega, zeta)
        }
        "EIShaper" => {
            // The pair and the third field are all read before presence is
            // checked, as `impulse_design` does within the pair.
            let design = impulse_design(shaper, data)?;
            let v_tol = read_field(data, "vibration_tolerance", &dimensionless_spec())?;
            let (Some((omega, zeta)), Some(v_tol)) = (design, v_tol) else {
                return Ok(None);
            };
            ImpulseTrain::ei(omega, zeta, v_tol)
        }
        "CascadedShaper" => {
            let trains = match data.fields.get("shapers") {
                Some(Value::List(items)) => {
                    // Build EVERY child before checking that each resolved, so
                    // a refused child outranks an unresolved sibling.
                    let children = items
                        .iter()
                        .map(build_train_for_shaper)
                        .collect::<Result<Vec<_>, _>>()?;
                    let Some(trains) = children.into_iter().collect::<Option<Vec<_>>>() else {
                        return Ok(None);
                    };
                    trains
                }
                _ => Vec::new(),
            };
            ImpulseTrain::cascade(&trains)
        }
        _ => return Ok(None),
    };
    Ok(Some(train))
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

/// The ONE reader of a TOTS-family shaper's parameters, shared by both
/// dispatch sites ([`eval_input_shape`] and `trampoline::input_shape_value`).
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

/// Build the canonical single-DOF gantry stand-in model for a TOTS-family
/// shaper (`TOTSShaper` / `RevoluteTOTSShaper`; see
/// [`super::tots::tots_kind`]).
///
/// Joint-kind-independent by construction: the model is the same canonical
/// stand-in for both halves of the family. Only the dimension each limit is
/// read in differs per joint kind ([`read_tots_shaper`]).
///
/// This is the θ-deferred placeholder: full Value marshalling of the shaper's
/// `modes` (`List<Mode>`) into a multi-mode `TotsModel` waits until the
/// Profile↔spline `Value` marshalling (`evaluate_profile`) is unblocked.
///
/// The canonical model mirrors the gantry fixture in `tots.rs` tests:
/// * 1-DOF mechanism, 1 kg mass, X-axis translation subspace.
/// * 1-mode modal model with a 10 Hz representative mode, ζ = 0.01.
/// * 1 effector location with unit participation coefficient.
fn canonical_tots_model() -> TotsModel {
    let link = LinkDesc {
        parent_to_child: SpatialTransform6::from_frame3(&Frame3::identity()),
        subspace: vec![SpatialVector6::from_array([0.0, 0.0, 0.0, 1.0, 0.0, 0.0])],
        mass: 1.0,
        com: [0.0; 3],
        inertia_about_com: [[0.0; 3]; 3],
    };
    TotsModel::new(
        MechanismModel { links: vec![link] },
        ModalModel {
            modes: vec![ModeDesc {
                freq_hz: 10.0,
                zeta: 0.01,
                joint_participation: vec![1.0],
            }],
        },
        vec![EffectorLocation {
            mode_coeffs: vec![1.0],
        }],
    )
    .expect("the canonical model has one participation entry for its one DOF")
}

/// Run the TOTS SQP loop for a TOTS-family shaper of joint kind `kind` on a
/// canonical single-DOF P2P stand-in parameterised by
/// [`read_tots_shaper`]'s reading of `shaper_data`.
///
/// Returns the [`TotsOutcome`] so the caller can map
/// `ConstraintInfeasible` → `Value::Undef` and
/// `Converged` / `NonConvergence` → profile echo; `None` — never a solve —
/// when the shaper refuses a field or no actuator limit covers the stand-in's
/// joint 0.
///
/// Full Value marshalling of the profile waypoints and the shaper's `modes`
/// into the solver is θ-deferred.
fn run_tots(shaper_data: &StructureInstanceData, kind: TotsKind) -> Option<TotsOutcome> {
    let shaper = read_tots_shaper(shaper_data, kind).ok()?;
    let params = TotsParams {
        joints: vec![JointWaypoints {
            start: 0.0,
            interior: vec![0.5],
            end: 1.0,
            vel_limit: shaper.vel_limit,
            acc_limit: shaper.acc_limit,
            max_force: shaper.max_force(0)?,
        }],
        t_initial: 3.0,
        vib_tol: shaper.vib_tol,
        n_grid: 30,
    };
    let model = canonical_tots_model();
    let config = SqpConfig {
        max_iters: shaper.max_iters,
        tol: shaper.tol,
        ..Default::default()
    };
    Some(solve_tots(params, &model, &config).outcome)
}

/// Evaluate `input_shape(profile, shaper)` — the thin `eval_trajectory`
/// dispatch arm (wired for both the `input_shape` and `input_shape_apply`
/// names; see [`crate::trajectory::eval_trajectory`]).
///
/// Argument contract — any deviation returns [`Value::Undef`] (the stdlib
/// bad-args convention, mirroring [`super::gcode_import::eval_gcode_import`]):
/// - exactly two arguments `(profile, shaper)`;
/// - both must be a [`Value::StructureInstance`];
/// - the shaper must resolve to an [`ImpulseTrain`] via
///   [`build_train_for_shaper`] (ZV/ZVD/EI/Cascaded), or be a TOTS-family
///   shaper (`TOTSShaper` / `RevoluteTOTSShaper`, one per joint kind) whose
///   fields read, whose actuator limits cover the stand-in's joint and whose
///   SQP run is feasible. A refused field, an uncovered joint, any other
///   shaper or an infeasible TOTS problem returns `Value::Undef` (the
///   compute-node path, `trampoline::input_shape_value`, is the one that
///   names a refused field or an uncovered joint: no Undef classifier covers
///   this builtin).
///
/// **Dispatch order**: the TOTS FAMILY is checked FIRST (λ arm), because
/// `build_train_for_shaper` returns `Ok(None)` for every member and would
/// otherwise immediately return `Value::Undef`. Family membership is decided
/// by [`super::tots::tots_kind`] — the single source of truth, shared with
/// `trampoline::input_shape_value` so the two arms cannot drift.
///
/// On success the shaped `Profile` is returned as a registry-free
/// [`Value::StructureInstance`] that **echoes the input profile's own**
/// [`StructureInstanceData`] — its existing `type_id` (so the value binds
/// cleanly into a typed `Profile` cell whose `type_id` the engine may validate
/// against the `StructureRegistry`), `type_name` (`"PiecewisePolynomialProfile"`),
/// `version`, and `fields`. Command-waveform resampling to new waypoints (via
/// `train.trailing_time` / `convolve_at`) is deferred to task θ — at ζ/λ the
/// Profile↔spline `Value` marshalling (`evaluate_profile`) is still a stub, so a
/// fully sample-evaluable shaped profile cannot be produced yet; echoing keeps
/// the result type-correct and the shaping observable now.
pub(crate) fn eval_input_shape(args: &[Value]) -> Value {
    let [profile, shaper] = args else {
        return Value::Undef;
    };
    let Value::StructureInstance(profile_data) = profile else {
        return Value::Undef;
    };
    let Value::StructureInstance(shaper_data) = shaper else {
        return Value::Undef;
    };

    if let Some(kind) = tots_kind(&shaper_data.type_name) {
        return match run_tots(shaper_data, kind) {
            // NonConvergence returns the solver's best feasible iterate (PRD:
            // W_TrajectorySolverNonConvergence), a valid shaped profile.
            Some(TotsOutcome::Converged | TotsOutcome::NonConvergence) => {
                Value::StructureInstance(profile_data.clone())
            }
            Some(TotsOutcome::ConstraintInfeasible) | None => Value::Undef,
        };
    }

    match build_train_for_shaper(shaper) {
        Ok(Some(_)) => Value::StructureInstance(profile_data.clone()),
        Ok(None) | Err(_) => Value::Undef,
    }
}

/// INV-PD-2's C1′ declaration for the `PiecewisePolynomialProfile` the `.ri`
/// `input_shape` body fallback builds (`input_shape_apply` →
/// [`eval_input_shape`]), when the `trajectory::input_shape` compute target is
/// not dispatched. On success it returns the caller's profile unchanged:
/// `mechanism`, `boundary` and `spline_kind` are honest echoes, but `waypoints`
/// is the caller's UNSHAPED command in a value that claims to be the shaped
/// profile, which #12269 owns.
#[rustfmt::skip]
#[cfg_attr(not(test), expect(dead_code, reason = "gate-only (D2): read by its partition test and the PVAC gate, never by production code"))]
// G-allow: gate-only declaration (D2), consumed by trajectory::input_shape's input_shape_fallback_declaration_holds via disposition_test_support::assert_builtin_declaration_holds and by the PVAC gate
pub(crate) const INPUT_SHAPE_PIECEWISE_POLYNOMIAL_PROFILE_DISPOSITIONS: FieldDispositionDeclaration = FieldDispositionDeclaration {
    producer: "input_shape",
    structure: "PiecewisePolynomialProfile",
    populated: &[
        "mechanism",
        "boundary",
        "spline_kind",
    ],
    degraded: &[],
    allowlisted: &[
        AllowlistedField { field: "waypoints", owner: 12269 },
    ],
};

#[cfg(test)]
mod tests;
