use std::collections::BTreeMap;

use reify_core::{Diagnostic, DimensionVector};
use reify_ir::arg_acceptance::ArgRejection;
use reify_ir::{Value, decode_direction};

use crate::dynamics::spatial::SpatialVector6;
use crate::helpers::trig_input;
use crate::loop_closure_value::JointValue;
use crate::orientation::normalize_quaternion;

mod joint;

use joint::{Joint, JointError, JointField, read_length3};

/// Evaluate a joints stdlib function by name.
///
/// Returns `Some(Value)` for known function names (including
/// `Some(Value::Undef)` on validation failure), or `None` for unknown names.
pub(crate) fn eval_joints(name: &str, args: &[Value]) -> Option<Value> {
    Some(match name {
        "prismatic" => {
            // Accept 2 args (axis, range) or 3 args (axis, range, pivot) — PRD §7.1.
            // A positional 3rd pivot arg matches the couple/planar/cylindrical precedent.
            if args.len() != 2 && args.len() != 3 {
                return Some(Value::Undef);
            }
            if axis_components(&args[0]).is_none() {
                return Some(Value::Undef);
            }
            if validate_range(&args[1], DimensionVector::LENGTH).is_none() {
                return Some(Value::Undef);
            }
            // The stored axis is the unit Direction itself; `joint_axis`
            // returns it unchanged.
            let origin = if args.len() == 3 {
                match pivot_to_origin(&args[2]) {
                    Some(o) => Some(o),
                    None => return Some(Value::Undef),
                }
            } else {
                None
            };
            make_joint("prismatic", args[0].clone(), args[1].clone(), origin)
        }
        "revolute" => {
            // Accept 2 args (axis, range) or 3 args (axis, range, pivot) — PRD §7.1.
            // A positional 3rd pivot arg matches the couple/planar/cylindrical precedent.
            if args.len() != 2 && args.len() != 3 {
                return Some(Value::Undef);
            }
            if axis_components(&args[0]).is_none() {
                return Some(Value::Undef);
            }
            if validate_range(&args[1], DimensionVector::ANGLE).is_none() {
                return Some(Value::Undef);
            }
            // The stored axis is the unit Direction itself; `joint_axis`
            // returns it unchanged.
            let origin = if args.len() == 3 {
                match pivot_to_origin(&args[2]) {
                    Some(o) => Some(o),
                    None => return Some(Value::Undef),
                }
            } else {
                None
            };
            make_joint("revolute", args[0].clone(), args[1].clone(), origin)
        }
        // 3-DOF planar joint: two prismatic DOFs (along axis_x and axis_y) plus one
        // revolute DOF (about axis_x × axis_y). Per PRD v0_2/kinematic-constraints.md
        // §"Decomposition plan" task 6.
        //
        // Signature: planar(axis_x, axis_y, range_x, range_y, range_theta)
        // where axis_x ⊥ axis_y (both Directions), range_x / range_y are LENGTH
        // ranges, range_theta is an ANGLE range. The two unit Directions are
        // stored in the Map unchanged.
        "planar" => {
            if args.len() != 5 {
                return Some(Value::Undef);
            }
            let unit_x = match axis_components(&args[0]) {
                Some(c) => c,
                None => return Some(Value::Undef),
            };
            let unit_y = match axis_components(&args[1]) {
                Some(c) => c,
                None => return Some(Value::Undef),
            };
            // Perpendicularity check: `|dot(unit_x, unit_y)| < 1e-9`, in
            // cos-angle units because both axes are unit. The tolerance's
            // rationale lives on `joint::PERPENDICULAR_TOLERANCE`, which
            // `Joint::from_value` enforces.
            let dot = unit_x[0] * unit_y[0] + unit_x[1] * unit_y[1] + unit_x[2] * unit_y[2];
            if dot.abs() >= 1e-9 {
                return Some(Value::Undef);
            }
            // Validate range_x: bounded, LENGTH-dimensioned.
            if validate_range(&args[2], DimensionVector::LENGTH).is_none() {
                return Some(Value::Undef);
            }
            // Validate range_y: bounded, LENGTH-dimensioned.
            if validate_range(&args[3], DimensionVector::LENGTH).is_none() {
                return Some(Value::Undef);
            }
            // Validate range_theta: bounded, ANGLE-dimensioned.
            if validate_range(&args[4], DimensionVector::ANGLE).is_none() {
                return Some(Value::Undef);
            }
            make_planar(
                args[0].clone(),
                args[1].clone(),
                args[2].clone(),
                args[3].clone(),
                args[4].clone(),
            )
        }
        // 3-DOF spherical joint: free rotation in SO(3), no translation.
        // Per PRD v0_2/kinematic-constraints.md §"Decomposition plan" task 4.
        //
        // Signature: spherical(range_angle: Range<Angle>) — single Range<Angle>
        // bounding the swing magnitude (axis-angle / cone half-angle). The joint
        // is axis-isotropic — there is no preferred direction — so no axis is
        // stored. The motion variable for `transform_at` is a unit quaternion
        // (`Value::Orientation`); Euler / axis-angle exposure is the user's
        // responsibility via composition of `orient_euler` / `orient_axis_angle`
        // and `orient_to_euler` / `orient_to_axis_angle`.
        "spherical" => {
            if args.len() != 1 {
                return Some(Value::Undef);
            }
            // Validate range_angle: bounded, ANGLE-dimensioned. Mirrors the
            // prismatic / revolute / planar precedent.
            if validate_range(&args[0], DimensionVector::ANGLE).is_none() {
                return Some(Value::Undef);
            }
            make_spherical(args[0].clone())
        }
        // 2-DOF cylindrical joint: composite of prismatic ⊕ revolute on a single
        // shared axis. Per PRD v0_2/kinematic-constraints.md §"Decomposition plan"
        // task 5.
        //
        // Signature: cylindrical(axis, translation_range, rotation_range)
        // where axis is a Direction, translation_range is a LENGTH range
        // (bounded), and rotation_range is an ANGLE range (bounded). The unit
        // Direction is stored unchanged.
        "cylindrical" => {
            if args.len() != 3 {
                return Some(Value::Undef);
            }
            if axis_components(&args[0]).is_none() {
                return Some(Value::Undef);
            }
            // Validate translation_range: bounded, LENGTH-dimensioned.
            if validate_range(&args[1], DimensionVector::LENGTH).is_none() {
                return Some(Value::Undef);
            }
            // Validate rotation_range: bounded, ANGLE-dimensioned.
            if validate_range(&args[2], DimensionVector::ANGLE).is_none() {
                return Some(Value::Undef);
            }
            make_cylindrical_joint(args[0].clone(), args[1].clone(), args[2].clone())
        }
        // 0-DOF group-only joint (sub-assembly grouping, clearance-pair filtering).
        // Per PRD v0_2/kinematic-constraints.md §"Decomposition plan" task 7.
        //
        // No axis or range: the joint has no motion variable, no 1D direction to
        // translate/rotate along, and no range to constrain. The resulting Map has
        // a single field `{ "kind": "fixed" }`, mirroring the `world` sentinel shape.
        "fixed" => {
            if !args.is_empty() {
                return Some(Value::Undef);
            }
            let mut m = BTreeMap::new();
            m.insert(
                Value::String("kind".to_string()),
                Value::String("fixed".to_string()),
            );
            Value::Map(m)
        }
        // `transform_at(joint, motion_var?)` — a joint's rigid-body Transform. The
        // 1-arg form is the 0-DOF fixed joint's canonical spelling (task 2688);
        // every other kind needs its motion value.
        "transform_at" => match args {
            [joint] => transform_at_value(joint, None),
            [joint, motion] => transform_at_value(joint, Some(motion)),
            _ => return Some(Value::Undef),
        }
        .unwrap_or(Value::Undef),
        "couple" => {
            // Validate arg count: 2 or 3
            if args.len() != 2 && args.len() != 3 {
                return Some(Value::Undef);
            }
            // The parent must parse as a prismatic or revolute joint.
            let is_prismatic = match Joint::from_value(&args[0]) {
                Ok(Joint::Prismatic { .. }) => true,
                Ok(Joint::Revolute { .. }) => false,
                _ => return Some(Value::Undef),
            };
            // Extract ratio: finite, dimensionless numeric (Real/Int/DIMENSIONLESS Scalar).
            // ratio_input rejects NaN, Inf, and dimensioned Scalars.
            let ratio_f64 = match ratio_input(&args[1]) {
                Some(r) => r,
                None => return Some(Value::Undef),
            };
            // Extract offset: use parent-dimension-keyed helper (length_input / trig_input):
            // a prismatic offset must be a LENGTH, a revolute one an ANGLE or bare radians.
            let offset_si = if args.len() == 3 {
                if is_prismatic {
                    match length_input(&args[2]) {
                        Ok(Some(d)) => d,
                        Ok(None) | Err(_) => return Some(Value::Undef),
                    }
                } else {
                    match trig_input(&args[2]) {
                        Some(r) => r,
                        None => return Some(Value::Undef),
                    }
                }
            } else {
                0.0
            };
            let offset = if is_prismatic {
                Value::length(offset_si)
            } else {
                Value::angle(offset_si)
            };
            make_coupling(args[0].clone(), Value::Real(ratio_f64), offset)
        }
        // ── Coupling specialisations (PRD task 8) ──────────────────────────────
        //
        // `screw`, `gear`, and `rack_and_pinion` are thin parameterised wrappers
        // around `couple()`.  Each computes a dimensionless f64 ratio from its
        // domain parameters and delegates to `couple(parent, Value::Real(ratio))`.
        // Parent-kind validation (must be prismatic/revolute, no nested coupling,
        // etc.) is intentionally delegated to `couple()` — if `couple` returns
        // `Value::Undef`, the wrapper propagates that Undef unchanged.
        // See design decisions in the task-2676 plan.json.
        //
        // End-to-end coverage lives in crates/reify-eval/tests/harness_fea_solver_e2e/kinematic_stdlib_smoke.rs.

        // `screw(parent, lead)` — wrap a prismatic driving joint as a screw.
        //
        // `lead` (metres per 2π coupling-input units) is converted to a
        // dimensionless ratio via `lead_si / (2π)` and delegated to `couple()`.
        // The canonical use passes a prismatic parent (linear input → scaled linear
        // output per turn).  Like all coupling specialisations, this wrapper is
        // dimension-agnostic — `couple()` also accepts a revolute parent, but
        // angular→angular is not a screw.  Parent-kind validation is intentionally
        // delegated to `couple()`.
        // PRD task 8: `Coupling(rotation, translation, ratio = lead / 2π)`.
        "screw" => {
            // Arity: exactly 2 args (parent, lead).
            if args.len() != 2 {
                return Some(Value::Undef);
            }
            // Parse lead as a LENGTH value (SI metres).
            let lead_si = match length_input(&args[1]) {
                Ok(Some(v)) => v,
                Ok(None) | Err(_) => return Some(Value::Undef),
            };
            // Compute the dimensionless ratio: lead / (2π).
            let ratio = lead_si / (2.0 * std::f64::consts::PI);
            // Invariant: length_input rejects non-finite leads, so ratio is finite by
            // construction. assert! preserves this defense-in-depth in release builds.
            assert!(
                ratio.is_finite(),
                "screw: ratio must be finite — length_input rejects non-finite leads"
            );
            // Delegate to couple() — parent validation and Map layout come from there.
            crate::eval_builtin("couple", &[args[0].clone(), Value::Real(ratio)])
        }

        // `gear(parent, teeth_a, teeth_b)` — wrap a revolute driving joint as a gear pair.
        //
        // Both tooth counts must be `Value::Int` with strictly positive values.
        // `ratio = -(teeth_b as f64) / (teeth_a as f64)` (negative for external mesh).
        // f64 precision: integers are represented exactly up to 2^53 ≈ 9×10^15;
        // all real gear tooth counts are far below this limit.
        // The canonical use passes a revolute parent (angular input → scaled angular
        // output).  Like all coupling specialisations, this wrapper is
        // dimension-agnostic — `couple()` also accepts a prismatic parent, but
        // linear→linear is not a gear.  Parent-kind validation is intentionally
        // delegated to `couple()`.
        // PRD task 8: `Coupling(rotation_a, rotation_b, ratio = -teeth_b / teeth_a)`.
        "gear" => {
            // Arity: exactly 3 args (parent, teeth_a, teeth_b).
            if args.len() != 3 {
                return Some(Value::Undef);
            }
            // Require teeth_a: strictly positive Int (prevents division by zero).
            let teeth_a = match &args[1] {
                Value::Int(i) if *i > 0 => *i,
                _ => return Some(Value::Undef),
            };
            // Require teeth_b: strictly positive Int (symmetry + non-physical 0-tooth rejected).
            let teeth_b = match &args[2] {
                Value::Int(i) if *i > 0 => *i,
                _ => return Some(Value::Undef),
            };
            // Compute ratio: negative for external mesh (reverses direction).
            let ratio = -(teeth_b as f64) / (teeth_a as f64);
            // Both teeth counts are strictly positive finite integers, so ratio is always finite
            // (i64-to-f64 is exact up to 2^53; division of two finite non-zero f64s is finite).
            assert!(
                ratio.is_finite(),
                "gear: ratio must be finite — teeth_a and teeth_b are validated positive Ints"
            );
            // Delegate to couple() — parent validation and Map layout come from there.
            crate::eval_builtin("couple", &[args[0].clone(), Value::Real(ratio)])
        }

        // `rack_and_pinion(parent, pitch_radius)` — wrap a prismatic driving joint as a rack-and-pinion.
        //
        // `pitch_radius` (metres) becomes the dimensionless coupling ratio directly:
        // `ratio = pitch_radius_si`.  The canonical use passes a prismatic parent
        // (linear input → `pitch_radius * linear` output).  Like all coupling
        // specialisations, this wrapper is dimension-agnostic — `couple()` also accepts
        // a revolute parent (angular→scaled angular), but that is not a rack-and-pinion.
        // Note: the coupling motion variable is interpreted as a length under the
        // current `couple` semantics.  Parent-kind validation is intentionally
        // delegated to `couple()`.
        // PRD task 8: `Coupling(rotation, translation, ratio = pitch_radius)`.
        // Identifier uses underscores because Reify identifiers do not allow hyphens.
        "rack_and_pinion" => {
            // Arity: exactly 2 args (parent, pitch_radius).
            if args.len() != 2 {
                return Some(Value::Undef);
            }
            // Parse pitch_radius as a LENGTH value (SI metres).
            let pitch_radius_si = match length_input(&args[1]) {
                Ok(Some(v)) => v,
                Ok(None) | Err(_) => return Some(Value::Undef),
            };
            // ratio = pitch_radius (dimensionless scaling factor for the coupling).
            let ratio = pitch_radius_si;
            // Invariant: length_input rejects non-finite pitch radii, so ratio is finite by
            // construction. assert! preserves this defense-in-depth in release builds.
            assert!(
                ratio.is_finite(),
                "rack_and_pinion: ratio must be finite — length_input rejects non-finite pitch_radius"
            );
            // Delegate to couple() — parent validation and Map layout come from there.
            crate::eval_builtin("couple", &[args[0].clone(), Value::Real(ratio)])
        }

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

/// The first LENGTH position of `name(args)` that [`length_input`] refuses,
/// with its argument name: exactly the positions the [`eval_joints`] arms read.
fn refused_length_position(name: &str, args: &[Value]) -> Option<(String, ArgRejection)> {
    let refused = |arg: &str, v: &Value| length_input(v).err().map(|r| (arg.to_string(), r));
    match (name, args) {
        ("screw", [_, lead]) => refused("lead", lead),
        ("rack_and_pinion", [_, pitch_radius]) => refused("pitch_radius", pitch_radius),
        ("couple", [parent, _, offset]) if joint_kind(parent) == Some("prismatic") => {
            refused("offset", offset)
        }
        ("transform_at", [joint, v]) => match (joint_kind(joint)?, v) {
            ("prismatic", _) => refused("v", v),
            ("planar", Value::List(items)) if items.len() == 3 => {
                refused("v[0]", &items[0]).or_else(|| refused("v[1]", &items[1]))
            }
            ("cylindrical", Value::List(items)) if items.len() == 2 => refused("v[0]", &items[0]),
            ("coupling", _)
                if joint_field(joint, "parent").and_then(joint_kind) == Some("prismatic") =>
            {
                refused("v", v)
            }
            _ => None,
        },
        _ => None,
    }
}

/// The `kind` string of a joint Map; `None` for any other value.
fn joint_kind(joint: &Value) -> Option<&str> {
    match joint_field(joint, "kind")? {
        Value::String(kind) => Some(kind),
        _ => None,
    }
}

/// The `key` field of a joint Map; `None` for any other value.
fn joint_field<'a>(joint: &'a Value, key: &str) -> Option<&'a Value> {
    match joint {
        Value::Map(map) => map.get(&Value::String(key.to_string())),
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

/// Read metres from a joint LENGTH position (a prismatic displacement, a
/// planar / cylindrical length component, a coupling offset, a screw lead, a
/// rack pitch radius).
///
/// - `Ok(Some(m))`: accepted, a finite LENGTH `Value::Scalar`.
/// - `Ok(None)`: unresolved (`Value::Undef`) or non-finite.
/// - `Err`: refused by dimension — a bare `Value::Real` / `Value::Int` included,
///   which would otherwise read as metres (the 10-vs-10mm hazard).
///
/// The value path maps both non-accepted arms to `Value::Undef`; [`diagnose`]
/// reports the `Err`. The one LENGTH motion-component reader is
/// [`crate::loop_closure::length_component`], shared with the loop-closure
/// binding reader so a bound and a driven displacement accept the same values.
fn length_input(v: &Value) -> Result<Option<f64>, ArgRejection> {
    crate::loop_closure::length_component(v)
}

/// The unit components of a Direction axis; `None` for any other value (a
/// Vector is not a direction).
fn axis_components(value: &Value) -> Option<[f64; 3]> {
    decode_direction(value).ok().map(|unit| unit.components())
}

/// Validate a range value: must be `Value::Range` with both lower and upper
/// bounds present, both sharing `expected_dim`.
///
/// Returns `Some(())` on success, `None` on any failure.
fn validate_range(value: &Value, expected_dim: DimensionVector) -> Option<()> {
    match value {
        Value::Range {
            lower: Some(lo),
            upper: Some(up),
            ..
        } => {
            if lo.dimension() == expected_dim && up.dimension() == expected_dim {
                Some(())
            } else {
                None
            }
        }
        _ => None,
    }
}

/// Canonical set of joint kinds recognized by the joints module.
///
/// Used by [`is_joint_value`] as the membership set for value-level
/// joint discrimination. Per-kind dispatch arms in `transform_at` and
/// `joint_jacobian_value` (this file) hardcode the same kind strings
/// directly in `match` arms — Rust `match` patterns do not support
/// runtime slice membership, so those arms **must be kept in sync with
/// this constant** when a new kind is added.
/// `mechanism::body()` validates joint-kind membership via `is_joint_value`.
///
/// Multi-DOF kinds: `"planar"` (3-DOF), `"spherical"` (3-DOF), and
/// `"cylindrical"` (2-DOF). These have explicit `None` arms in
/// `loop_closure::value_for_joint` and `loop_closure::joint_range_midpoint`
/// because the f64-per-joint signature of `chain_transform` /
/// `chain_jacobian_fd` cannot represent multi-DOF motion variables; see
/// `loop_closure::MULTI_DOF_KINDS`.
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

/// The subset of [`JOINT_KINDS`] that have a single free motion variable
/// (a drive DOF) and may therefore appear in `bind`, `dim`, `sweep`, and
/// `sweep_grid`.
///
/// = `JOINT_KINDS` minus `{"coupling", "fixed"}`:
/// - **prismatic** — translates along an axis (LENGTH DOF)
/// - **revolute** — rotates about an axis (ANGLE DOF)
/// - **cylindrical** — translates + rotates about the same axis (2-DOF,
///   currently rejected by `driving_joint_kind` for single-driver sweeps)
/// - **planar** — translates in a plane + rotates about its normal (3-DOF,
///   same limitation)
/// - **spherical** — rotates about any axis through the origin (3-DOF,
///   same limitation)
///
/// Coupling and fixed joints are **non-driving**: coupling's motion is
/// derived from a parent joint's DOF (it has no independent free variable)
/// and fixed has zero DOF.  Passing either to `bind`/`dim`/`sweep` is an
/// error surfaced as `E_MECHANISM_NONDRIVING_JOINT`.
///
/// **Known v0.1 behavior for multi-DOF driving joints
/// (cylindrical/planar/spherical):** `is_driving_joint` returns `true` for
/// these kinds, so `bind(planar/cylindrical/spherical, v)` is accepted and
/// constructs a binding Map without further validation.  `dim`/`sweep` call
/// `driving_joint_kind`, which returns `None` for multi-DOF joints and falls
/// through to plain `Value::Undef` — no diagnostic is emitted.  This silent
/// path is intentional for this task's scope (coupling/fixed only) and is not
/// a regression; a future task should surface a distinct diagnostic for
/// unsupported multi-DOF driving joints (tracked as a v0.1 limitation
/// separate from `E_MECHANISM_NONDRIVING_JOINT`).
///
/// Tied to [`JOINT_KINDS`] via slice membership — a future kind addition
/// only needs to be made in the constant; `is_driving_joint` follows.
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
    let mut m = BTreeMap::new();
    m.insert(
        Value::String("kind".to_string()),
        Value::String("coupling".to_string()),
    );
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
    let mut m = BTreeMap::new();
    m.insert(
        Value::String("kind".to_string()),
        Value::String("planar".to_string()),
    );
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
    let mut m = BTreeMap::new();
    m.insert(
        Value::String("kind".to_string()),
        Value::String("spherical".to_string()),
    );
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
    let mut m = BTreeMap::new();
    m.insert(
        Value::String("kind".to_string()),
        Value::String("cylindrical".to_string()),
    );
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

/// Build a joint `Value::Map` with the standard layout: `"kind"`, `"axis"`, `"range"`,
/// and optionally `"origin"` (PRD §7.1 — inserted only when `Some`, absent ⇒ byte-identical
/// map to pre-change).
fn make_joint(kind: &str, axis: Value, range: Value, origin: Option<Value>) -> Value {
    let mut m = BTreeMap::new();
    m.insert(
        Value::String("kind".to_string()),
        Value::String(kind.to_string()),
    );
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
