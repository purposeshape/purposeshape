//! Value and core-struct builders shared by the trajectory submodules' test modules.

use reify_core::DimensionVector;
use reify_ir::{PersistentMap, StructureInstanceData, Value};

use super::simulate::{EndEffectorTrackData, Pose3};

/// A registry-free `Value::StructureInstance` with `type_name` + fields,
/// mirroring the eval-side `mint_instance` shape (same fixture pattern as
/// `dynamics/trampoline.rs` tests). Used to build distinguishable `Value`
/// inputs whose `content_hash` folds in every field.
pub(super) fn instance(type_name: &str, fields: Vec<(String, Value)>) -> Value {
    let fields: PersistentMap<String, Value> = fields.into_iter().collect();
    Value::StructureInstance(Box::new(StructureInstanceData::registry_free(
        type_name, fields,
    )))
}

/// Loose tolerance for marshalled-spline knot-interpolation assertions
/// (the spline math itself is tested to 1e-12 in `spline.rs`; here we only
/// confirm the `Value`→core marshalling wired the right knots/values).
pub(super) const SPLINE_TOL: f64 = 1e-9;

/// A `Time` scalar `Value` (SI seconds), the shape a `Waypoint.t` field
/// carries on the eval path.
pub(super) fn time(s: f64) -> Value {
    Value::Scalar {
        si_value: s,
        dimension: DimensionVector::TIME,
    }
}

/// A per-joint `List<Real>` `Value` (a `Waypoint.values` or velocity list).
pub(super) fn reals(vs: &[f64]) -> Value {
    Value::List(vs.iter().map(|&v| Value::Real(v)).collect())
}

/// An `Option<List<JointValue>>` field — `Value::Option(Some(List))` when
/// supplied, `Value::Option(None)` otherwise (the eval-layer encoding of a
/// Reify `Option`, per `reify_ir::Value::Option`).
fn opt_reals(o: Option<&[f64]>) -> Value {
    match o {
        Some(vs) => Value::Option(Some(Box::new(reals(vs)))),
        None => Value::Option(None),
    }
}

/// A `Waypoint` `Value::StructureInstance` (t scalar SI; values List<Real>;
/// vels/accels Option<List<Real>>) as `value_to_multijoint_spline` reads it.
pub(super) fn waypoint(t: f64, values: &[f64], vels: Option<&[f64]>, accels: Option<&[f64]>) -> Value {
    instance(
        "Waypoint",
        vec![
            ("t".to_string(), time(t)),
            ("values".to_string(), reals(values)),
            ("vels".to_string(), opt_reals(vels)),
            ("accels".to_string(), opt_reals(accels)),
        ],
    )
}

/// A `SplineKind` enum `Value` (`variant` ∈ {`CubicSpline`, `QuinticSpline`}).
pub(super) fn spline_kind(variant: &str) -> Value {
    Value::Enum {
        type_name: "SplineKind".to_string(),
        variant: variant.to_string(),
        payload: vec![],
    }
}

/// A `PiecewisePolynomialProfile` `Value::StructureInstance` with the four
/// eval-path fields (mechanism / waypoints / boundary / spline_kind).
pub(super) fn pp_profile(waypoints: Vec<Value>, boundary: Value, kind: Value) -> Value {
    instance(
        "PiecewisePolynomialProfile",
        vec![
            ("mechanism".to_string(), Value::Real(0.0)),
            ("waypoints".to_string(), Value::List(waypoints)),
            ("boundary".to_string(), boundary),
            ("spline_kind".to_string(), kind),
        ],
    )
}

/// A 1-joint natural-cubic profile through `values` at `t0 + [0, 0.5, 1]`.
/// Dyadic knots keep the knot differences exact for any dyadic `t0`.
pub(super) fn natural_cubic_profile_from(t0: f64, values: [f64; 3]) -> Value {
    pp_profile(
        vec![
            waypoint(t0, &[values[0]], None, None),
            waypoint(t0 + 0.5, &[values[1]], None, None),
            waypoint(t0 + 1.0, &[values[2]], None, None),
        ],
        instance("NaturalSpline", vec![]),
        spline_kind("CubicSpline"),
    )
}

/// Read a profile `Value`'s waypoints as `(t, values)` pairs — `t` a `Scalar
/// TIME`, `values` a `List<Real>`. Panics on any other shape: the impl must
/// emit exactly the eval-path Waypoint encoding `value_to_multijoint_spline`
/// reads back (so a shaped profile round-trips through the simulator).
pub(super) fn read_waypoints(v: &Value) -> Vec<(f64, Vec<f64>)> {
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

/// A one-waypoint profile: recognisable, but nothing to fit or re-time.
pub(super) fn single_waypoint_profile() -> Value {
pp_profile(
    vec![waypoint(0.0, &[0.0], None, None)],
    instance("NaturalSpline", vec![]),
    spline_kind("CubicSpline"),
)
}

/// A per-node `Vector3` `Value::Vector([Real, Real, Real])` — the modal
/// `Mode.shape` element shape, per `compute_targets::modal_result::build_mode`.
fn vec3(c: [f64; 3]) -> Value {
    Value::Vector(c.iter().map(|&x| Value::Real(x)).collect())
}

/// A `Mode` `Value::StructureInstance` (frequency Hz; damping_ratio ζ) whose
/// `shape` field is `shape` as given, well-formed or not: the one place the
/// `Mode` field list is spelled. [`mode`] and [`one_dof_mode`] build on it.
pub(super) fn mode_with_shape(freq_hz: f64, zeta: f64, shape: Value) -> Value {
    instance(
        "Mode",
        vec![
            ("frequency".to_string(), Value::Real(freq_hz)),
            ("damping_ratio".to_string(), Value::Real(zeta)),
            ("shape".to_string(), shape),
        ],
    )
}

/// A `Mode` `Value::StructureInstance` (frequency Hz; damping_ratio ζ;
/// shape List<Vector3>) as the modal eval path emits it.
pub(super) fn mode(freq_hz: f64, zeta: f64, shape: &[[f64; 3]]) -> Value {
    mode_with_shape(
        freq_hz,
        zeta,
        Value::List(shape.iter().map(|&c| vec3(c)).collect()),
    )
}

/// Two per-node `Vector3`s, as a modal result spells a mode shape: six
/// components, one per FE-node translation, none of them a joint DOF.
pub(super) const TWO_NODE_SHAPE: [[f64; 3]; 2] = [[1.0, 0.0, 0.0], [0.0, 0.0, 1.0]];

/// A `Mode` whose `shape` is the single-entry joint participation `[[p]]`
/// that the one-DOF placeholder mechanism (`mech : Real`, one prismatic-X
/// link) requires: one entry per mechanism DOF.
///
/// No modal producer emits this shape: `modal_analysis` emits one `Vector3`
/// per FE node, which the simulator refuses. It stands in for the joint
/// participation a node↔joint mapping would supply. Use [`mode`] for a
/// per-node shape.
pub(super) fn one_dof_mode(freq_hz: f64, zeta: f64, participation: f64) -> Value {
    mode_with_shape(
        freq_hz,
        zeta,
        Value::List(vec![Value::Vector(vec![Value::Real(participation)])]),
    )
}

/// A `ModalResult` `Value::StructureInstance` wrapping a `modes` list.
pub(super) fn modal_result(modes: Vec<Value>) -> Value {
    instance("ModalResult", vec![("modes".to_string(), Value::List(modes))])
}

/// `instance` with field `key` set to `value` (inserted or replaced).
pub(super) fn with_field(instance: Value, key: &str, value: Value) -> Value {
    let Value::StructureInstance(mut data) = instance else {
        panic!("with_field: {key} must be set on a StructureInstance");
    };
    data.fields.insert(key.to_string(), value);
    Value::StructureInstance(data)
}

/// `instance` with field `key` removed.
pub(super) fn without_field(instance: Value, key: &str) -> Value {
    let Value::StructureInstance(mut data) = instance else {
        panic!("without_field: {key} must be removed from a StructureInstance");
    };
    data.fields.remove(&key.to_string());
    Value::StructureInstance(data)
}

/// An impulse shaper of structure `type_name` at `hz` Hz and damping ratio
/// `zeta`: every field `ZVShaper` and `ZVDShaper` declare, as their `.ri`
/// constructors fill them (`EIShaper` also declares `vibration_tolerance`).
pub(super) fn impulse_shaper(type_name: &str, hz: f64, zeta: f64) -> Value {
    instance(
        type_name,
        vec![
            (
                "target_frequency".to_string(),
                Value::Scalar {
                    si_value: hz,
                    dimension: DimensionVector::FREQUENCY,
                },
            ),
            ("damping_ratio".to_string(), Value::Real(zeta)),
        ],
    )
}

/// `ZVShaper(hz, zeta)`.
pub(super) fn zv_shaper(hz: f64, zeta: f64) -> Value {
    impulse_shaper("ZVShaper", hz, zeta)
}

/// `CascadedShaper(shapers)`.
pub(super) fn cascaded_shaper(shapers: Vec<Value>) -> Value {
    instance(
        "CascadedShaper",
        vec![("shapers".to_string(), Value::List(shapers))],
    )
}

/// A TOTS-family shaper with every field its declaration has: the two
/// kinematic limits, one non-binding 1000 N (or N·m) actuator limit on joint
/// 0, `modes`, and the `.ri` solver defaults (100 iterations, tolerance 1e-6).
///
/// `type_name` is `TOTSShaper` (linear) or `RevoluteTOTSShaper`. It selects
/// the dimension each limit is spelled in (m·s⁻¹ / m·s⁻² / N or rad·s⁻¹ /
/// rad·s⁻² / N·m); the SI magnitudes are the arguments for both.
pub(super) fn tots_shaper(
    type_name: &str,
    velocity_limit: f64,
    acceleration_limit: f64,
    vibration_tolerance: f64,
    modes: Vec<Value>,
) -> Value {
    let (velocity, acceleration, limit_type, force) = match type_name {
        "TOTSShaper" => (
            DimensionVector::VELOCITY,
            DimensionVector::ACCELERATION,
            "JointLimit",
            DimensionVector::FORCE,
        ),
        "RevoluteTOTSShaper" => (
            DimensionVector::ANGULAR_VELOCITY,
            DimensionVector::ANGULAR_VELOCITY.div(&DimensionVector::TIME),
            "RevoluteJointLimit",
            DimensionVector::TORQUE,
        ),
        other => panic!("{other} is not a TOTS-family shaper"),
    };
    let scalar = |si_value, dimension| Value::Scalar {
        si_value,
        dimension,
    };
    let limit = instance(
        limit_type,
        vec![
            ("joint".to_string(), Value::Real(0.0)),
            ("max_force".to_string(), scalar(1000.0, force)),
        ],
    );
    instance(
        type_name,
        vec![
            (
                "velocity_limit".to_string(),
                scalar(velocity_limit, velocity),
            ),
            (
                "acceleration_limit".to_string(),
                scalar(acceleration_limit, acceleration),
            ),
            (
                "vibration_tolerance".to_string(),
                Value::Real(vibration_tolerance),
            ),
            ("max_iters".to_string(), Value::Int(100)),
            ("tol".to_string(), Value::Real(1e-6)),
            ("modes".to_string(), Value::List(modes)),
            ("actuator_limits".to_string(), Value::List(vec![limit])),
        ],
    )
}

/// A `Pose3` whose Z position carries the per-`(location, time)` marker `z`
/// (orientation identity). `track_data_to_value` flattens `position` to its
/// Z component — the core maps scalar modal vibration onto the Z axis
/// (`[0, 0, s]`, `simulate.rs`), so Z is the only pose component the
/// `EndEffectorTrack` `Value` preserves.
fn pose_z(z: f64) -> Pose3 {
    Pose3 {
        position: [0.0, 0.0, z],
        quaternion: [1.0, 0.0, 0.0, 0.0],
    }
}

/// A populated `EndEffectorTrackData` with `n_loc` locations × `n_times`
/// times in the core's `[location][time]` convention: nominal Z = 0;
/// vibration Z = the scalar marker `10·loc + t`; combined = nominal +
/// vibration (so the flattened combined Z equals the marker and
/// `combined − nominal` equals the vibration scalar).
pub(super) fn populated_track(n_loc: usize, n_times: usize) -> EndEffectorTrackData {
    let t_samples: Vec<f64> = (0..n_times).map(|t| t as f64 * 0.5).collect();
    let nominal_pose: Vec<Vec<Pose3>> = (0..n_loc)
        .map(|_| (0..n_times).map(|_| pose_z(0.0)).collect())
        .collect();
    let vibration_offset: Vec<Vec<[f64; 3]>> = (0..n_loc)
        .map(|loc| {
            (0..n_times)
                .map(|t| [0.0, 0.0, (10 * loc + t) as f64])
                .collect()
        })
        .collect();
    let combined_pose: Vec<Vec<Pose3>> = (0..n_loc)
        .map(|loc| {
            (0..n_times)
                .map(|t| pose_z((10 * loc + t) as f64))
                .collect()
        })
        .collect();
    EndEffectorTrackData {
        t_samples,
        nominal_pose,
        vibration_offset,
        combined_pose,
    }
}

/// Read a `Value::Real`, panicking otherwise (the three marshalled matrices
/// must be `List<List<Real>>`).
pub(super) fn as_real(v: &Value) -> f64 {
    match v {
        Value::Real(r) => *r,
        other => panic!("expected a Real, got {other:?}"),
    }
}
