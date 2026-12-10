//! The rigid motions that turn space about a LINE rather than about the origin:
//! `rotation_about(point, dir, angle)` and its half-turn `c2_about(point, dir)`.
//! Names fixed by docs/prds/v0_6/assembly-derivation-toolbox.md §8 contract (v);
//! semantics in docs/reify-stdlib-reference.md ("Axis-line rotations").

use std::borrow::Cow;
use std::f64::consts::PI;

use reify_core::{Diagnostic, DimensionVector};
use reify_ir::{Value, decode_direction};

use crate::geometry::{compose_transforms, decompose_point3};
use crate::orientation::{axis_angle_orientation, non_direction_diagnostic};

/// The exact set of names `eval_axis_line_rotation` evaluates: the dispatcher
/// declines any name not listed here. reify-eval's `registry_drift_tests` pins
/// this list against the compiler's orientation families.
pub const AXIS_LINE_ROTATION_DISPATCH_NAMES: &[&str] = &["rotation_about", "c2_about"];

/// One call's arguments, read by position. [`read_call`] is the only place
/// either builtin's call shape is spelled, so the evaluator and [`diagnose`]
/// cannot disagree about which shapes are accepted or where `dir` sits.
struct AxisLineCall<'a> {
    pivot: &'a Value,
    dir: &'a Value,
    angle: Cow<'a, Value>,
}

/// `None` for any other name or a wrong arity: the call is a silent Undef.
fn read_call<'a>(name: &str, args: &'a [Value]) -> Option<AxisLineCall<'a>> {
    match (name, args) {
        ("rotation_about", [pivot, dir, angle]) => Some(AxisLineCall {
            pivot,
            dir,
            angle: Cow::Borrowed(angle),
        }),
        ("c2_about", [pivot, dir]) => Some(AxisLineCall {
            pivot,
            dir,
            angle: Cow::Owned(Value::angle(PI)),
        }),
        _ => None,
    }
}

pub(crate) fn eval_axis_line_rotation(name: &str, args: &[Value]) -> Option<Value> {
    if !AXIS_LINE_ROTATION_DISPATCH_NAMES.contains(&name) {
        return None;
    }
    Some(read_call(name, args).map_or(Value::Undef, |call| {
        rotation_about(call.pivot, call.dir, &call.angle)
    }))
}

/// The post-`Undef` classifier: an Error `ArgTypeMismatch` when a correctly
/// sized call's `dir` is a non-Direction (direction-typing C11). `None`
/// otherwise: a wrong arity or a pivot fault stays a silent Undef, and an
/// Undef `dir` was diagnosed where it arose.
pub fn diagnose(name: &str, args: &[Value]) -> Option<Diagnostic> {
    let AxisLineCall { dir, .. } = read_call(name, args)?;
    if dir.is_undef() {
        return None;
    }
    decode_direction(dir)
        .err()
        .map(|error| non_direction_diagnostic(name, "dir", error))
}

/// translate(p) ∘ R(dir, angle) ∘ translate(−p) for a Direction `dir`, composed
/// in exactly the right-nested order a hand-written `transform_compose` uses,
/// so the result is bit-identical to that spelling.
fn rotation_about(point: &Value, dir: &Value, angle: &Value) -> Value {
    let Some((p, dim)) = decompose_point3(point) else {
        return Value::Undef;
    };
    if dim != DimensionVector::LENGTH {
        return Value::Undef;
    }
    let turn = axis_angle_orientation(&[dir.clone(), angle.clone()]);
    if turn.is_undef() {
        return Value::Undef;
    }
    let to_pivot = translation(p);
    // `0.0 - c`, not `-c`: keeps zero components +0.0 like a user's `0mm`
    // literal (Value equality is bit-pattern equality).
    let from_pivot = translation(p.map(|c| 0.0 - c));
    let rotate = Value::Transform {
        rotation: Box::new(turn),
        translation: Box::new(length_vec3([0.0; 3])),
    };
    compose_transforms(&to_pivot, &compose_transforms(&rotate, &from_pivot))
}

fn translation(t: [f64; 3]) -> Value {
    Value::Transform {
        rotation: Box::new(Value::Orientation {
            w: 1.0,
            x: 0.0,
            y: 0.0,
            z: 0.0,
        }),
        translation: Box::new(length_vec3(t)),
    }
}

fn length_vec3(t: [f64; 3]) -> Value {
    Value::Vector(t.map(Value::length).to_vec())
}
