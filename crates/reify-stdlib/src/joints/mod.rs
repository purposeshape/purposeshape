use std::collections::BTreeMap;

use reify_core::{Diagnostic, DimensionVector};
use reify_ir::arg_acceptance::ArgRejection;
use reify_ir::{JointKind, Value};

use crate::dynamics::spatial::SpatialVector6;
use crate::helpers::trig_input;
use crate::loop_closure::length_component;
use crate::loop_closure_value::JointValue;
use crate::orientation::normalize_quaternion;

mod joint;

use joint::{Joint, JointError, JointField, read_length3};

/// Evaluate a joints stdlib function by name.
///
/// Returns `Some(Value)` for known function names (including
/// `Some(Value::Undef)` on validation failure), or `None` for unknown names.
pub(crate) fn eval_joints(name: &str, args: &[Value]) -> Option<Value> {
    if let Some(kind) = JointKind::from_ctor_name(name) {
        return Some(construct(kind, name, args).unwrap_or(Value::Undef));
    }
    Some(match name {
        // `transform_at(joint, motion_var?)` — a joint's rigid-body Transform. The
        // 1-arg form is the 0-DOF fixed joint's canonical spelling (task 2688);
        // every other kind needs its motion value.
        "transform_at" => match args {
            [joint] => transform_at_value(joint, None),
            [joint, motion] => transform_at_value(joint, Some(motion)),
            _ => return Some(Value::Undef),
        }
        .unwrap_or(Value::Undef),
        // The four field accessors return the stored field of a well-formed
        // joint (Undef when its kind has no such field); a joint
        // `Joint::from_value` rejects is Undef.
        "joint_axis" => stored_field(args, JointField::Axis),
        "joint_range" => stored_field(args, JointField::Range),
        "joint_ratio" => stored_field(args, JointField::Ratio),
        "joint_offset" => stored_field(args, JointField::Offset),
        // The joint's `JacobianColumn`s (dpose/dq, NOT a Twist), each a
        // `Map { "angular", "linear" }` of DIMENSIONLESS Vector3s.
        "joint_jacobian" => match args {
            [joint] => jacobian_columns_value(joint).unwrap_or(Value::Undef),
            _ => Value::Undef,
        },
        _ => return None,
    })
}

/// Build a joint of `kind` with its constructor `name`. The arguments are only
/// shaped here (arity, pivot lifting, coupling-ratio arithmetic); whether the
/// Map is a well-formed joint is `Joint::from_value`'s one decision, so `None`
/// covers both a mis-shaped call and a rejected Map.
fn construct(kind: JointKind, name: &str, args: &[Value]) -> Option<Value> {
    let joint = match kind {
        JointKind::Prismatic | JointKind::Revolute => axial_joint(kind, args)?,
        JointKind::Coupling => coupling_joint(name, args)?,
        JointKind::Fixed => match args {
            [] => Value::Map(kind_entries(JointKind::Fixed)),
            _ => return None,
        },
        JointKind::Cylindrical => match args {
            [axis, translation_range, rotation_range] => make_cylindrical_joint(
                axis.clone(),
                translation_range.clone(),
                rotation_range.clone(),
            ),
            _ => return None,
        },
        JointKind::Planar => match args {
            [axis_x, axis_y, range_x, range_y, range_theta] => make_planar(
                axis_x.clone(),
                axis_y.clone(),
                range_x.clone(),
                range_y.clone(),
                range_theta.clone(),
            ),
            _ => return None,
        },
        JointKind::Spherical => match args {
            [range_angle] => make_spherical(range_angle.clone()),
            _ => return None,
        },
    };
    Joint::from_value(&joint).ok().map(|_| joint)
}

/// `prismatic` / `revolute(axis, range, pivot?)`: the optional positional pivot
/// (PRD §7.1) becomes the joint's `origin`.
fn axial_joint(kind: JointKind, args: &[Value]) -> Option<Value> {
    let (axis, range, origin) = match args {
        [axis, range] => (axis, range, None),
        [axis, range, pivot] => (axis, range, Some(pivot_to_origin(pivot)?)),
        _ => return None,
    };
    Some(make_joint(kind, axis.clone(), range.clone(), origin))
}

/// The coupling constructors. `screw`, `gear` and `rack_and_pinion` (PRD task 8)
/// each derive a dimensionless ratio from their domain parameters and couple
/// their parent at it; none checks the parent's kind beyond [`couple`]'s, so a
/// screw over a revolute parent is accepted although angular→angular is not a
/// screw. End-to-end coverage: reify-eval's kinematic_stdlib_smoke.
fn coupling_joint(name: &str, args: &[Value]) -> Option<Value> {
    match (name, args) {
        ("couple", [parent, ratio]) => couple(parent, ratio_input(ratio)?, None),
        ("couple", [parent, ratio, offset]) => couple(parent, ratio_input(ratio)?, Some(offset)),
        // `lead` is metres per 2π of coupling input: ratio = lead / 2π.
        ("screw", [parent, lead]) => {
            let lead = length_component(lead).ok()??;
            couple(parent, lead / (2.0 * std::f64::consts::PI), None)
        }
        // An external mesh reverses direction: ratio = -teeth_b / teeth_a.
        ("gear", [parent, Value::Int(teeth_a), Value::Int(teeth_b)])
            if *teeth_a > 0 && *teeth_b > 0 =>
        {
            couple(parent, -(*teeth_b as f64) / (*teeth_a as f64), None)
        }
        // ratio = pitch_radius in metres.
        ("rack_and_pinion", [parent, pitch_radius]) => {
            couple(parent, length_component(pitch_radius).ok()??, None)
        }
        _ => None,
    }
}

/// A coupling following `parent`, which must parse as a prismatic or revolute
/// joint, at `ratio`. The offset is read in the parent's motion dimension (a
/// LENGTH for a prismatic; an ANGLE or bare radians for a revolute) and
/// defaults to zero.
fn couple(parent: &Value, ratio: f64, offset: Option<&Value>) -> Option<Value> {
    let offset = match Joint::from_value(parent).ok()? {
        Joint::Prismatic { .. } => Value::length(match offset {
            Some(offset) => length_component(offset).ok()??,
            None => 0.0,
        }),
        Joint::Revolute { .. } => Value::angle(match offset {
            Some(offset) => trig_input(offset)?,
            None => 0.0,
        }),
        _ => return None,
    };
    Some(make_coupling(parent.clone(), Value::Real(ratio), offset))
}

/// Post-`Value::Undef` classifier for the joint builtins that read a LENGTH
/// position (`transform_at`, `couple`, `screw`, `rack_and_pinion`), drained by
/// reify-expr's `emit_undef_builtin_diagnostics`. A position refused by
/// dimension, a bare number included, is one `DimensionedArgRejected` Error
/// naming the argument; an unresolved (`Value::Undef`) argument is never
/// diagnosed.
pub fn diagnose(name: &str, args: &[Value]) -> Option<Diagnostic> {
    let (arg, rejection) = refused_length_position(name, args)?;
    Some(rejection.to_error(name, &arg))
}

/// The first LENGTH position of `name(args)` that [`length_component`] refuses,
/// with its argument name: exactly the positions the joints builtins read. A
/// joint `Joint::from_value` rejects is the fault itself, so its positions are
/// not diagnosed.
fn refused_length_position(name: &str, args: &[Value]) -> Option<(String, ArgRejection)> {
    let refused = |arg: &str, v: &Value| length_component(v).err().map(|r| (arg.to_string(), r));
    match (name, args) {
        ("screw", [_, lead]) => refused("lead", lead),
        ("rack_and_pinion", [_, pitch_radius]) => refused("pitch_radius", pitch_radius),
        ("couple", [parent, _, offset]) => match Joint::from_value(parent).ok()? {
            Joint::Prismatic { .. } => refused("offset", offset),
            _ => None,
        },
        ("transform_at", [joint, v]) => match (Joint::from_value(joint).ok()?, v) {
            (Joint::Prismatic { .. }, _) => refused("v", v),
            (Joint::Planar { .. }, Value::List(items)) if items.len() == 3 => {
                refused("v[0]", &items[0]).or_else(|| refused("v[1]", &items[1]))
            }
            (Joint::Cylindrical { .. }, Value::List(items)) if items.len() == 2 => {
                refused("v[0]", &items[0])
            }
            (Joint::Coupling { parent, .. }, _) if matches!(*parent, Joint::Prismatic { .. }) => {
                refused("v", v)
            }
            _ => None,
        },
        _ => None,
    }
}

/// `transform_at(joint, motion?)`: the joint's Transform at its raw motion
/// argument, or, with no motion argument, a fixed joint's Transform at its
/// 0-DOF value.
fn transform_at_value(joint: &Value, motion: Option<&Value>) -> Result<Value, JointError> {
    let joint = Joint::from_value(joint)?;
    let q = match (motion, &joint) {
        (Some(motion), _) => joint.read_motion_arg(motion)?,
        (None, Joint::Fixed { .. }) => JointValue::Scalar(0.0),
        (None, other) => return Err(JointError::MissingMotion { kind: other.kind() }),
    };
    joint.transform(&q)
}

/// `joint_jacobian(joint)`: the joint's analytic Jacobian columns, encoded by
/// count. No column (a fixed joint) is the zero `{angular, linear}` Map, so
/// every joint yields a well-formed column; one column is that Map; several
/// are a List in the joint's motion-value order.
fn jacobian_columns_value(joint: &Value) -> Result<Value, JointError> {
    let joint = Joint::from_value(joint)?;
    Ok(match joint.jacobian_columns()?.as_slice() {
        [] => make_jacobian([0.0; 3], [0.0; 3]),
        [column] => make_jacobian(column.angular(), column.linear()),
        columns => {
            // KCC-γ §11.1 producer-side signal: a multi-DOF joint's analytic
            // columns are available (the chain Jacobian still composes them by
            // FD in `chain_jacobian_fd`).
            tracing::debug!(
                target: "reify_stdlib::joints",
                kind = joint.kind().as_str(),
                "joint_jacobian analytic columns available"
            );
            Value::List(
                columns
                    .iter()
                    .map(|column| make_jacobian(column.angular(), column.linear()))
                    .collect(),
            )
        }
    })
}

/// The motion-subspace columns S_i of a joint Value (see
/// [`Joint::motion_subspace`]): `Err` for a value `Joint::from_value` rejects
/// and for a coupling, which has no subspace of its own.
pub(crate) fn motion_subspace_columns(joint: &Value) -> Result<Vec<SpatialVector6>, JointError> {
    Joint::from_value(joint)?.motion_subspace()
}

/// The stored `field` of `args`' one well-formed joint, `Value::Undef` when the
/// joint's kind has no such field.
fn stored_field(args: &[Value], field: JointField) -> Value {
    match args {
        [joint @ Value::Map(map)] if Joint::from_value(joint).is_ok() => map
            .get(&Value::String(field.key().to_string()))
            .cloned()
            .unwrap_or(Value::Undef),
        _ => Value::Undef,
    }
}

/// Build a Jacobian Map with the standard `{ "angular", "linear" }` layout,
/// where each value is a `Value::Vector` of three `Value::Real` components.
fn make_jacobian(angular: [f64; 3], linear: [f64; 3]) -> Value {
    let mut m = BTreeMap::new();
    m.insert(
        Value::String("angular".to_string()),
        Value::Vector(vec![
            Value::Real(angular[0]),
            Value::Real(angular[1]),
            Value::Real(angular[2]),
        ]),
    );
    m.insert(
        Value::String("linear".to_string()),
        Value::Vector(vec![
            Value::Real(linear[0]),
            Value::Real(linear[1]),
            Value::Real(linear[2]),
        ]),
    );
    Value::Map(m)
}

/// Extract a dimensionless ratio from a `couple` ratio argument.
///
/// Accepts:
/// - `Value::Scalar { dimension: DIMENSIONLESS, .. }` with finite si_value.
/// - `Value::Real(r)` (finite) — treated as dimensionless ratio directly.
/// - `Value::Int(i)` — treated as dimensionless ratio directly.
///
/// Returns `None` for any other variant (wrong dimension, non-finite, NaN, Inf).
fn ratio_input(v: &Value) -> Option<f64> {
    match v {
        Value::Scalar {
            si_value,
            dimension,
        } => {
            if *dimension == DimensionVector::DIMENSIONLESS && si_value.is_finite() {
                Some(*si_value)
            } else {
                None
            }
        }
        Value::Real(r) if r.is_finite() => Some(*r),
        Value::Int(i) => Some(*i as f64),
        _ => None,
    }
}

/// The kind tags of every joint kind, the membership set [`is_joint_value`]
/// tests. `mechanism::body()` validates joint-kind membership via
/// `is_joint_value`.
pub(crate) const JOINT_KINDS: &[&str] = &[
    "prismatic",
    "revolute",
    "coupling",
    "fixed",
    "planar",
    "spherical",
    "cylindrical",
];

/// Returns `true` when `v` is a `Value::Map` whose `kind` field is one of
/// the strings in [`JOINT_KINDS`]. Used by `mechanism::body()` for
/// `at`-arg validation and (combined with the world-sentinel check) for
/// parent-arg validation.
///
/// Tied to `JOINT_KINDS` via `contains` so a future kind addition only
/// needs to be made in the constant — the predicate follows automatically.
pub(crate) fn is_joint_value(v: &Value) -> bool {
    match v {
        Value::Map(m) => matches!(
            m.get(&Value::String("kind".to_string())),
            Some(Value::String(s)) if JOINT_KINDS.contains(&s.as_str())
        ),
        _ => false,
    }
}

/// The subset of [`JOINT_KINDS`] with a free motion variable (a drive DOF),
/// which may therefore appear in `bind`, `dim`, `sweep`, and `sweep_grid`.
///
/// Coupling and fixed joints are **non-driving**: coupling's motion is
/// derived from a parent joint's DOF (it has no independent free variable)
/// and fixed has zero DOF.  Passing either to `bind`/`dim`/`sweep` is an
/// error surfaced as `E_MECHANISM_NONDRIVING_JOINT`.
///
/// The drift-guard unit test `driving_joint_kinds_is_subset_of_joint_kinds_and_complement_is_coupling_and_fixed`
/// asserts `DRIVING_JOINT_KINDS ⊆ JOINT_KINDS` and that the complement
/// is exactly `{coupling, fixed}`.
pub(crate) const DRIVING_JOINT_KINDS: &[&str] =
    &["prismatic", "revolute", "cylindrical", "planar", "spherical"];

/// Returns `true` when `v` is a `Value::Map` whose `kind` field is one of
/// the strings in [`DRIVING_JOINT_KINDS`].
///
/// Used by `snapshot::eval_snapshot` (`bind` arm) and
/// `sweep::eval_sweep` (`dim` / `sweep` / `sweep_grid` arms) to reject
/// coupling and fixed joints before constructing a binding or sweep-dim Map.
/// `JointKind::is_driving` is its typed twin for the loop-closure solve.
///
/// Tied to [`DRIVING_JOINT_KINDS`] via `contains` so a future kind addition
/// only needs to be made in the constant — the predicate follows automatically.
pub(crate) fn is_driving_joint(v: &Value) -> bool {
    match v {
        Value::Map(m) => matches!(
            m.get(&Value::String("kind".to_string())),
            Some(Value::String(s)) if DRIVING_JOINT_KINDS.contains(&s.as_str())
        ),
        _ => false,
    }
}

/// Discriminator string embedded in the error Map returned by
/// [`make_nondriving_joint_error`].  Matched by the `detect_nondriving_joint_errors`
/// detector in `engine_eval.rs` to emit `E_MECHANISM_NONDRIVING_JOINT`.
pub(crate) const NONDRIVING_JOINT_ERROR: &str = "nondriving_joint";

/// Build an error `Value::Map` for a non-driving joint passed to
/// `bind`, `dim`, `sweep`, or `sweep_grid`.
///
/// Layout (alphabetical `BTreeMap` key order):
/// - `"error"` → `"nondriving_joint"` (the `detect_nondriving_joint_errors`
///   discriminator)
/// - `"error_message"` → a human-readable description listing which joint
///   kinds are driving and noting that coupling/fixed have no free motion
///   variable
/// - `"joint"` → the offending joint Value (for structural dedup in the
///   detector: two structurally-equal joints → one diagnostic)
///
/// Mirrors `make_duplicate_solid_error` in `mechanism.rs` (the
/// error/error_message Map-decoration pattern from task 4308).
pub(crate) fn make_nondriving_joint_error(joint: Value) -> Value {
    let mut m = BTreeMap::new();
    m.insert(
        Value::String("error".to_string()),
        Value::String(NONDRIVING_JOINT_ERROR.to_string()),
    );
    m.insert(
        Value::String("error_message".to_string()),
        Value::String(
            "non-driving joint passed to bind/dim/sweep: coupling and fixed joints \
             have no free motion variable; use a driving joint (prismatic, revolute, \
             cylindrical, planar, or spherical)"
                .to_string(),
        ),
    );
    m.insert(Value::String("joint".to_string()), joint);
    Value::Map(m)
}

/// Build a coupling `Value::Map` with the four-key layout:
/// `"kind"`, `"offset"`, `"parent"`, `"ratio"`.
///
/// Keys are in alphabetical order as `BTreeMap` sorts them, matching the
/// pattern of `make_joint`.  `ratio` is stored as `Value::Real` (already
/// extracted to f64 by the caller).
fn make_coupling(parent: Value, ratio: Value, offset: Value) -> Value {
    let mut m = kind_entries(JointKind::Coupling);
    m.insert(Value::String("offset".to_string()), offset);
    m.insert(Value::String("parent".to_string()), parent);
    m.insert(Value::String("ratio".to_string()), ratio);
    Value::Map(m)
}

/// Build a planar joint `Value::Map` with the six-key layout:
/// `"axis_x"`, `"axis_y"`, `"kind"`, `"range_theta"`, `"range_x"`, `"range_y"`.
///
/// Keys are in BTreeMap alphabetical order.  The axes are the caller's unit
/// Directions, stored unchanged, as in `make_joint`.
fn make_planar(
    axis_x: Value,
    axis_y: Value,
    range_x: Value,
    range_y: Value,
    range_theta: Value,
) -> Value {
    let mut m = kind_entries(JointKind::Planar);
    m.insert(Value::String("axis_x".to_string()), axis_x);
    m.insert(Value::String("axis_y".to_string()), axis_y);
    m.insert(Value::String("range_x".to_string()), range_x);
    m.insert(Value::String("range_y".to_string()), range_y);
    m.insert(Value::String("range_theta".to_string()), range_theta);
    Value::Map(m)
}

/// Build a spherical joint `Value::Map` with the two-key layout:
/// `"kind"`, `"range_angle"`.
///
/// Keys are in BTreeMap alphabetical order. The spherical joint is axis-isotropic
/// (no preferred direction), so no axis is stored. The `range_angle` value is
/// a `Value::Range` of `Angle`-dimensioned bounds — see PRD task 4 design
/// decision: the range bounds the rotation magnitude (axis-angle / cone
/// half-angle) regardless of the axis direction.
fn make_spherical(range_angle: Value) -> Value {
    let mut m = kind_entries(JointKind::Spherical);
    m.insert(Value::String("range_angle".to_string()), range_angle);
    Value::Map(m)
}

/// Build a cylindrical joint `Value::Map` with the four-key layout:
/// `"axis"`, `"kind"`, `"rotation_range"`, `"translation_range"`.
///
/// Keys are in `BTreeMap` alphabetical order, mirroring `make_joint` /
/// `make_planar` / `make_spherical`.  The axis is the caller's unit
/// Direction, stored unchanged.
///
/// Design intent (PRD task 5): the cylindrical joint is the flat composite
/// of prismatic ⊕ revolute on a single shared axis.  Storing translation_range
/// and rotation_range at the top level (rather than nesting prismatic/revolute
/// children) avoids axis duplication and keeps `joint_axis` working unchanged.
fn make_cylindrical_joint(axis: Value, translation_range: Value, rotation_range: Value) -> Value {
    let mut m = kind_entries(JointKind::Cylindrical);
    m.insert(Value::String("axis".to_string()), axis);
    m.insert(
        Value::String("translation_range".to_string()),
        translation_range,
    );
    m.insert(Value::String("rotation_range".to_string()), rotation_range);
    Value::Map(m)
}

/// Lift a pivot value into an SE(3) origin `Value::Transform` for use as a joint's
/// `"origin"` key.  Accepts three forms (KIN-OFFSET α + δ):
///
/// - **`Value::Point(3)` / `Value::Vector(3)`** (α, back-compat): each component must be
///   a finite LENGTH Scalar.  Emits `Transform{ rotation=identity, translation=Vector(3) }`.
/// - **`Value::Frame { origin, basis }`** (δ, task 4394): lifts the Frame's basis orientation
///   as the rotation and the Frame's origin point as the translation.  The Frame's origin
///   must have three finite LENGTH components (same discipline as the α arms — `frame3`
///   itself accepts dimensionless points, so this helper enforces the LENGTH requirement).
///   The basis is normalized via `normalize_quaternion`; a zero-norm or non-finite basis
///   returns `None`.
///
/// Returns `None` (→ `Value::Undef` at the constructor call site) if:
/// - the value is not one of the accepted forms,
/// - any origin component is not a finite LENGTH Scalar, or
/// - the basis quaternion is non-finite or zero-norm.
///
/// Resolves PRD §7.1 / §11 Q1 + Q3: positional 3rd pivot arg → "origin" key.
/// Dimensionless pivots (bare `Real`) are rejected to avoid silently mis-scaling
/// `point3(40,0,0)` as 40 m instead of the user's intended 40 mm (PRD B9 rationale).
fn pivot_to_origin(pivot: &Value) -> Option<Value> {
    // ── α back-compat: Point3 / Vector3 → pure-translation origin ──────────────
    if let Value::Point(c) | Value::Vector(c) = pivot {
        let vals = read_length3(c)?;
        return Some(Value::Transform {
            rotation: Box::new(Value::Orientation {
                w: 1.0,
                x: 0.0,
                y: 0.0,
                z: 0.0,
            }),
            translation: Box::new(Value::Vector(vec![
                Value::length(vals[0]),
                Value::length(vals[1]),
                Value::length(vals[2]),
            ])),
        });
    }

    // ── δ (task 4394): Frame3 → oriented origin (basis→rotation, origin→translation) ──
    if let Value::Frame { origin, basis } = pivot {
        // Validate origin: must be Point(3) with finite LENGTH components.
        let comps = match origin.as_ref() {
            Value::Point(c) => c,
            _ => return None,
        };
        let vals = read_length3(comps)?;
        // Validate + normalize basis: must be a finite, non-zero-norm Orientation.
        let (w, x, y, z) = match basis.as_ref() {
            Value::Orientation { w, x, y, z } => (*w, *x, *y, *z),
            _ => return None,
        };
        let normalized_rot = normalize_quaternion(w, x, y, z)?;
        return Some(Value::Transform {
            rotation: Box::new(normalized_rot),
            translation: Box::new(Value::Vector(vec![
                Value::length(vals[0]),
                Value::length(vals[1]),
                Value::length(vals[2]),
            ])),
        });
    }

    None
}

/// Write the relate-solved mount `Frame` into a joint `Value::Map`'s `"origin"` key
/// (geometric-joints δ, task 4398 — the Resolution-node seam).
///
/// This is the write side of the mount→origin handshake: after ζ's per-scope relate-solve
/// yields a concrete mount `Value::Frame` for a joint's mounting datums, call this
/// function to stamp it into the joint Map's `"origin"` field so that `transform_at`
/// composes `origin ∘ motion` (the KIN-OFFSET α pre-compose path, task 4331).
///
/// # Lift
///
/// Reuses [`pivot_to_origin`]'s `Value::Frame{ origin, basis }` arm (added by task 4394)
/// to lift the mount Frame into a `Value::Transform{rotation, translation}` — the exact
/// type the `"origin"` field expects (PRD §4.2).  Basis normalization and LENGTH-dimension
/// validation are delegated entirely to `pivot_to_origin`.
///
/// # B9 byte-identical discipline
///
/// Mirrors [`make_joint`]'s `Some`-only insert: if `joint` is not a `Value::Map`, OR
/// `pivot_to_origin(mount)` yields `None` (the mount is not liftable — not a Frame /
/// Point / Vector with valid LENGTH components and finite basis), the `joint` is returned
/// **unchanged** (byte-identical).  No `"origin"` key is inserted, and nothing about
/// the caller's Map is disturbed.
///
/// This means joints that a scope does NOT mount carry no `"origin"` key — preserving
/// the pre-task 4398 byte-identical contract for unmounted joints.
pub fn set_mount_origin(joint: Value, mount: &Value) -> Value {
    // Only Map joints and liftable mounts receive an origin write.
    let mut m = match joint {
        Value::Map(m) => m,
        other => return other, // not a Map: byte-identical (B9).
    };
    match pivot_to_origin(mount) {
        Some(transform) => {
            m.insert(Value::String("origin".to_string()), transform);
            Value::Map(m)
        }
        None => Value::Map(m), // not liftable: byte-identical (B9).
    }
}

/// The entries every joint Map starts from: its `kind` tag.
fn kind_entries(kind: JointKind) -> BTreeMap<Value, Value> {
    BTreeMap::from([(
        Value::String("kind".to_string()),
        Value::String(kind.as_str().to_string()),
    )])
}

/// Build a joint `Value::Map` with the standard layout: `"kind"`, `"axis"`, `"range"`,
/// and optionally `"origin"` (PRD §7.1 — inserted only when `Some`, absent ⇒ byte-identical
/// map to pre-change).
fn make_joint(kind: JointKind, axis: Value, range: Value, origin: Option<Value>) -> Value {
    let mut m = kind_entries(kind);
    m.insert(Value::String("axis".to_string()), axis);
    m.insert(Value::String("range".to_string()), range);
    // Insert "origin" only when Some — absent origin leaves the map byte-identical to pre-change.
    if let Some(o) = origin {
        m.insert(Value::String("origin".to_string()), o);
    }
    Value::Map(m)
}

#[cfg(test)]
mod tests;
