use std::collections::BTreeMap;

use reify_core::DimensionVector;
use reify_core::vecmath;
use reify_ir::{DecodeDirectionError, UnitVec3, Value, decode_direction, quaternion_is_finite};

use crate::helpers::{sanitize_value, tensor_components_f64, trig_input};

/// The exact set of names `eval_orientation` evaluates: the dispatcher declines
/// any name not listed here, so an arm without an entry is dead. reify-eval's
/// `registry_drift_tests` pins this list against the compiler's orientation
/// families.
pub const ORIENTATION_DISPATCH_NAMES: &[&str] = &[
    "orient_identity",
    "orient_quaternion",
    "orient_euler",
    "orient_basis",
    "orient_look_at",
    "orient_log",
    "orient_inverse",
    "orient_compose",
    "orient_to_euler",
    "orient_to_axis_angle",
    "orient_slerp",
    "orient_exp",
    "orient_axis_angle",
];

pub(crate) fn eval_orientation(name: &str, args: &[Value]) -> Option<Value> {
    if !ORIENTATION_DISPATCH_NAMES.contains(&name) {
        return None;
    }
    Some(match name {
        "orient_identity" => {
            if args.is_empty() {
                Value::Orientation {
                    w: 1.0,
                    x: 0.0,
                    y: 0.0,
                    z: 0.0,
                }
            } else {
                Value::Undef
            }
        }
        "orient_quaternion" => {
            if args.len() != 4 {
                return Some(Value::Undef);
            }
            // Quaternion components are pure numbers — reject dimensioned Scalars.
            if args[0].dimension() != DimensionVector::DIMENSIONLESS
                || args[1].dimension() != DimensionVector::DIMENSIONLESS
                || args[2].dimension() != DimensionVector::DIMENSIONLESS
                || args[3].dimension() != DimensionVector::DIMENSIONLESS
            {
                return Some(Value::Undef);
            }
            match (
                args[0].as_f64(),
                args[1].as_f64(),
                args[2].as_f64(),
                args[3].as_f64(),
            ) {
                (Some(w), Some(x), Some(y), Some(z)) => {
                    normalize_quaternion(w, x, y, z).unwrap_or(Value::Undef)
                }
                _ => Value::Undef,
            }
        }
        "orient_euler" => {
            if args.len() != 4 {
                return Some(Value::Undef);
            }
            // A qualified `EulerConvention` enum value is the SOLE accepted
            // convention form (task #6082, item-4 ruling). The raw lowercase
            // string path was removed outright, taking its case-sensitivity
            // trap ("xyz" worked, "XYZ" silently gave Undef) with it; a String
            // convention is now rejected here and, before eval is ever reached,
            // diagnosed statically as an ArgTypeMismatch.
            //
            // The dispatch table below is keyed on the variant spelling
            // EXACTLY as declared in `stdlib/geometry_traits.ri` — uppercase —
            // so the variant is matched directly. It used to be lowercased
            // first, which was residue of the removed raw-string path: once
            // that path was gone the conversion existed only to bridge two
            // spellings of one concept, at the cost of a heap allocation on
            // every call (this constructor runs per iteration inside the
            // kinematic loop-closure solver).
            let convention = match &args[0] {
                Value::Enum { type_name, variant, .. } if type_name == "EulerConvention" => {
                    variant.as_str()
                }
                _ => return Some(Value::Undef),
            };
            let a = match trig_input(&args[1]) {
                Some(v) => v,
                None => return Some(Value::Undef),
            };
            let b = match trig_input(&args[2]) {
                Some(v) => v,
                None => return Some(Value::Undef),
            };
            let c = match trig_input(&args[3]) {
                Some(v) => v,
                None => return Some(Value::Undef),
            };
            let axes: [usize; 3] = match convention {
                "XYZ" => [0, 1, 2],
                "XZY" => [0, 2, 1],
                "YXZ" => [1, 0, 2],
                "YZX" => [1, 2, 0],
                "ZXY" => [2, 0, 1],
                "ZYX" => [2, 1, 0],
                "XYX" => [0, 1, 0],
                "XZX" => [0, 2, 0],
                "YXY" => [1, 0, 1],
                "YZY" => [1, 2, 1],
                "ZXZ" => [2, 0, 2],
                "ZYZ" => [2, 1, 2],
                _ => return Some(Value::Undef),
            };
            // Compose q = q_a * q_b * q_c (intrinsic: multiply left-to-right)
            let q1 = elementary_rotation_quat(axes[0], a);
            let q2 = elementary_rotation_quat(axes[1], b);
            let q3 = elementary_rotation_quat(axes[2], c);
            let q12 = vecmath::quat_mul(q1.into(), q2.into());
            let [w, x, y, z] = vecmath::quat_mul(q12, q3.into());
            normalize_quaternion(w, x, y, z).unwrap_or(Value::Undef)
        }
        "orient_basis" => {
            let Ok([x, y, z]) = classify_direction_args(args, &ORIENT_BASIS_PARAMS) else {
                return Some(Value::Undef);
            };
            orientation_from_basis(x, y, z).unwrap_or(Value::Undef)
        }
        "orient_look_at" => {
            let Ok([forward, up]) = classify_direction_args(args, &ORIENT_LOOK_AT_PARAMS) else {
                return Some(Value::Undef);
            };
            // Gram-Schmidt: z = forward (already unit), x = the unit up × z
            // under the one parallel rule (forward ∥ up is Undef), y = z × x.
            let z = forward;
            let Ok(x) = UnitVec3::from_cross(up, z) else {
                return Some(Value::Undef);
            };
            let x = x.components();
            let y = reify_core::vecmath::cross3(z, x);
            orientation_from_basis(x, y, z).unwrap_or(Value::Undef)
        }
        "orient_log" => {
            if args.len() != 1 {
                return Some(Value::Undef);
            }
            let (w, x, y, z) = match &args[0] {
                Value::Orientation { w, x, y, z } => (*w, *x, *y, *z),
                _ => return Some(Value::Undef),
            };
            if !quaternion_is_finite(w, x, y, z) {
                return Some(Value::Undef);
            }
            // log(q) = (axis * angle) where angle = 2*atan2(|v|, w), axis = v/|v|.
            // Near identity (|v| ≈ 0), use leading-order Taylor: log ≈ 2*(x,y,z).
            //
            // The emitted components carry ANGLE (slot 7, `rad`) — #6080. The axis
            // is a unit dimensionless direction and the magnitude is the angle, so
            // under reify's dimensional algebra the product is ANGLE. This is the
            // same dimension `orient_to_axis_angle` already gives its `angle` field
            // (`Value::angle`, below); the two spellings of the same rotation must
            // agree.
            let v_norm = (x * x + y * y + z * z).sqrt();
            const EPS: f64 = 1e-12;
            let (lx, ly, lz) = if v_norm < EPS {
                (2.0 * x, 2.0 * y, 2.0 * z)
            } else {
                let angle = 2.0 * v_norm.atan2(w);
                let scale = angle / v_norm;
                (scale * x, scale * y, scale * z)
            };
            if !lx.is_finite() || !ly.is_finite() || !lz.is_finite() {
                return Some(Value::Undef);
            }
            Value::Vector(vec![
                Value::angle(lx),
                Value::angle(ly),
                Value::angle(lz),
            ])
        }
        "orient_inverse" => {
            if args.len() != 1 {
                return Some(Value::Undef);
            }
            let (w, x, y, z) = match &args[0] {
                Value::Orientation { w, x, y, z } => (*w, *x, *y, *z),
                _ => return Some(Value::Undef),
            };
            if !quaternion_is_finite(w, x, y, z) {
                return Some(Value::Undef);
            }
            // For unit quaternion q=(w,x,y,z), inverse equals conjugate (w,-x,-y,-z).
            sanitize_value(normalize_quaternion(w, -x, -y, -z).unwrap_or(Value::Undef))
        }
        "orient_compose" => {
            if args.len() != 2 {
                return Some(Value::Undef);
            }
            let a = match &args[0] {
                Value::Orientation { w, x, y, z } => (*w, *x, *y, *z),
                _ => return Some(Value::Undef),
            };
            let b = match &args[1] {
                Value::Orientation { w, x, y, z } => (*w, *x, *y, *z),
                _ => return Some(Value::Undef),
            };
            if !quaternion_is_finite(a.0, a.1, a.2, a.3)
                || !quaternion_is_finite(b.0, b.1, b.2, b.3)
            {
                return Some(Value::Undef);
            }
            let [w, x, y, z] = vecmath::quat_mul(a.into(), b.into());
            sanitize_value(normalize_quaternion(w, x, y, z).unwrap_or(Value::Undef))
        }
        "orient_to_euler" => {
            if args.len() != 2 {
                return Some(Value::Undef);
            }
            // SUBJECT-FIRST (task #6082, F3): args are (q, convention).
            // This decomposer matches its siblings orient_log(q) /
            // orient_to_axis_angle(q) / orient_inverse(q) / transform_log(t),
            // all of which take the subject at argument 0. The sibling
            // CONSTRUCTOR `orient_euler` stays convention-FIRST on purpose: its
            // convention selects the meaning of the three angle arguments that
            // follow, matching R_xyz(a, b, c) notation.
            let (w, x, y, z) = match &args[0] {
                Value::Orientation { w, x, y, z } => (*w, *x, *y, *z),
                _ => return Some(Value::Undef),
            };
            // A qualified `EulerConvention` enum value is the SOLE accepted
            // convention form (task #6082, item-4 ruling) — see the matching
            // note on `orient_euler` above, including why the arm table below
            // is keyed on the uppercase variant spelling directly.
            let convention = match &args[1] {
                Value::Enum { type_name, variant, .. } if type_name == "EulerConvention" => {
                    variant.as_str()
                }
                _ => return Some(Value::Undef),
            };
            if !quaternion_is_finite(w, x, y, z) {
                return Some(Value::Undef);
            }
            // Quaternion → rotation matrix R (row-major).
            let r00 = 1.0 - 2.0 * (y * y + z * z);
            let r01 = 2.0 * (x * y - w * z);
            let r02 = 2.0 * (x * z + w * y);
            let r10 = 2.0 * (x * y + w * z);
            let r11 = 1.0 - 2.0 * (x * x + z * z);
            let r12 = 2.0 * (y * z - w * x);
            let r20 = 2.0 * (x * z - w * y);
            let r21 = 2.0 * (y * z + w * x);
            let r22 = 1.0 - 2.0 * (x * x + y * y);
            // Tolerance for asin/acos clamping near singularities. We clamp the
            // input to [-1, 1] for numerical safety, then detect the singularity
            // if the clamped value is within EPS_SING of ±1.
            const EPS_SING: f64 = 1.0e-7;
            let clamp = |v: f64| v.clamp(-1.0, 1.0);
            let (a, b, c) = match convention {
                // ── Tait-Bryan ───────────────────────────────────────────────
                "XYZ" => {
                    let s = clamp(r02);
                    let bb = s.asin();
                    if (s.abs() - 1.0).abs() < EPS_SING {
                        // sin(b) ≈ ±1 → cos(b) ≈ 0
                        (0.0, bb, r10.atan2(r11))
                    } else {
                        ((-r12).atan2(r22), bb, (-r01).atan2(r00))
                    }
                }
                "XZY" => {
                    let s = clamp(-r01);
                    let bb = s.asin();
                    if (s.abs() - 1.0).abs() < EPS_SING {
                        (0.0, bb, (-r20).atan2(r22))
                    } else {
                        (r21.atan2(r11), bb, r02.atan2(r00))
                    }
                }
                "YXZ" => {
                    let s = clamp(-r12);
                    let bb = s.asin();
                    if (s.abs() - 1.0).abs() < EPS_SING {
                        (0.0, bb, (-r01).atan2(r00))
                    } else {
                        (r02.atan2(r22), bb, r10.atan2(r11))
                    }
                }
                "YZX" => {
                    let s = clamp(r10);
                    let bb = s.asin();
                    if (s.abs() - 1.0).abs() < EPS_SING {
                        (0.0, bb, r21.atan2(r22))
                    } else {
                        ((-r20).atan2(r00), bb, (-r12).atan2(r11))
                    }
                }
                "ZXY" => {
                    let s = clamp(r21);
                    let bb = s.asin();
                    if (s.abs() - 1.0).abs() < EPS_SING {
                        (0.0, bb, r02.atan2(r00))
                    } else {
                        ((-r01).atan2(r11), bb, (-r20).atan2(r22))
                    }
                }
                "ZYX" => {
                    let s = clamp(-r20);
                    let bb = s.asin();
                    if (s.abs() - 1.0).abs() < EPS_SING {
                        (0.0, bb, (-r12).atan2(r11))
                    } else {
                        (r10.atan2(r00), bb, r21.atan2(r22))
                    }
                }
                // ── Proper Euler ─────────────────────────────────────────────
                "XYX" => {
                    let bb = clamp(r00).acos();
                    if bb.sin().abs() < EPS_SING {
                        // β ≈ 0 or π → singularity. Set α = 0.
                        if r00 > 0.0 {
                            (0.0, bb, r21.atan2(r11))
                        } else {
                            (0.0, bb, (-r21).atan2(r11))
                        }
                    } else {
                        (r10.atan2(-r20), bb, r01.atan2(r02))
                    }
                }
                "XZX" => {
                    let bb = clamp(r00).acos();
                    if bb.sin().abs() < EPS_SING {
                        if r00 > 0.0 {
                            (0.0, bb, (-r12).atan2(r11))
                        } else {
                            (0.0, bb, r12.atan2(-r11))
                        }
                    } else {
                        (r20.atan2(r10), bb, r02.atan2(-r01))
                    }
                }
                "YXY" => {
                    let bb = clamp(r11).acos();
                    if bb.sin().abs() < EPS_SING {
                        if r11 > 0.0 {
                            (0.0, bb, (-r20).atan2(r00))
                        } else {
                            (0.0, bb, r20.atan2(r00))
                        }
                    } else {
                        (r01.atan2(r21), bb, r10.atan2(-r12))
                    }
                }
                "YZY" => {
                    let bb = clamp(r11).acos();
                    if bb.sin().abs() < EPS_SING {
                        if r11 > 0.0 {
                            (0.0, bb, (-r20).atan2(r00))
                        } else {
                            (0.0, bb, (-r20).atan2(-r00))
                        }
                    } else {
                        (r21.atan2(-r01), bb, r12.atan2(r10))
                    }
                }
                "ZXZ" => {
                    let bb = clamp(r22).acos();
                    if bb.sin().abs() < EPS_SING {
                        if r22 > 0.0 {
                            (0.0, bb, r10.atan2(r11))
                        } else {
                            (0.0, bb, (-r10).atan2(-r11))
                        }
                    } else {
                        (r02.atan2(-r12), bb, r20.atan2(r21))
                    }
                }
                "ZYZ" => {
                    let bb = clamp(r22).acos();
                    if bb.sin().abs() < EPS_SING {
                        if r22 > 0.0 {
                            (0.0, bb, r10.atan2(r00))
                        } else {
                            (0.0, bb, r10.atan2(-r00))
                        }
                    } else {
                        (r12.atan2(r02), bb, r21.atan2(-r20))
                    }
                }
                _ => return Some(Value::Undef),
            };
            if !a.is_finite() || !b.is_finite() || !c.is_finite() {
                return Some(Value::Undef);
            }
            Value::List(vec![Value::angle(a), Value::angle(b), Value::angle(c)])
        }
        "orient_to_axis_angle" => {
            if args.len() != 1 {
                return Some(Value::Undef);
            }
            let (w, x, y, z) = match &args[0] {
                Value::Orientation { w, x, y, z } => (*w, *x, *y, *z),
                _ => return Some(Value::Undef),
            };
            if !quaternion_is_finite(w, x, y, z) {
                return Some(Value::Undef);
            }
            let v_norm = (x * x + y * y + z * z).sqrt();
            const EPS: f64 = 1e-12;
            let (axis, angle) = if v_norm < EPS {
                // Identity: canonical [1,0,0] axis with zero angle.
                ([1.0, 0.0, 0.0], 0.0)
            } else {
                let a = 2.0 * v_norm.atan2(w);
                ([x / v_norm, y / v_norm, z / v_norm], a)
            };
            let Ok(axis) = UnitVec3::from_vector(axis) else {
                return Some(Value::Undef);
            };
            let mut m = BTreeMap::new();
            m.insert(Value::String("angle".to_string()), Value::angle(angle));
            m.insert(Value::String("axis".to_string()), Value::Direction(axis));
            Value::Map(m)
        }
        "orient_slerp" => {
            if args.len() != 3 {
                return Some(Value::Undef);
            }
            let (aw, ax, ay, az) = match &args[0] {
                Value::Orientation { w, x, y, z } => (*w, *x, *y, *z),
                _ => return Some(Value::Undef),
            };
            let (mut bw, mut bx, mut by, mut bz) = match &args[1] {
                Value::Orientation { w, x, y, z } => (*w, *x, *y, *z),
                _ => return Some(Value::Undef),
            };
            if !quaternion_is_finite(aw, ax, ay, az) || !quaternion_is_finite(bw, bx, by, bz) {
                return Some(Value::Undef);
            }
            // t must be a pure number (Real or DIMENSIONLESS Scalar). Dimensioned
            // Scalars (e.g. Angle) are rejected.
            if args[2].dimension() != DimensionVector::DIMENSIONLESS {
                return Some(Value::Undef);
            }
            let t = match args[2].as_f64() {
                Some(t) => t,
                None => return Some(Value::Undef),
            };
            if !t.is_finite() {
                return Some(Value::Undef);
            }
            // Choose short-path on the 3-sphere by negating b if dot(a, b) < 0.
            let mut dot = aw * bw + ax * bx + ay * by + az * bz;
            if dot < 0.0 {
                bw = -bw;
                bx = -bx;
                by = -by;
                bz = -bz;
                dot = -dot;
            }
            // Clamp dot to [-1, 1] for numerical safety before acos.
            if dot > 1.0 {
                dot = 1.0;
            }
            const EPS: f64 = 1e-10;
            let (w_a, w_b) = if 1.0 - dot < EPS {
                // Near-collinear: fall back to linear interpolation, normalize after.
                (1.0 - t, t)
            } else {
                let theta = dot.acos();
                let s = theta.sin();
                (((1.0 - t) * theta).sin() / s, (t * theta).sin() / s)
            };
            let w = w_a * aw + w_b * bw;
            let x = w_a * ax + w_b * bx;
            let y = w_a * ay + w_b * by;
            let z = w_a * az + w_b * bz;
            sanitize_value(normalize_quaternion(w, x, y, z).unwrap_or(Value::Undef))
        }
        "orient_exp" => {
            if args.len() != 1 {
                return Some(Value::Undef);
            }
            let (comps, dim) = match tensor_components_f64(&args[0]) {
                Some(c) if c.0.len() == 3 => c,
                _ => return Some(Value::Undef),
            };
            // The rotation vector is axis * angle, so it carries ANGLE (#6080) —
            // the exact dimension `orient_log` emits, which is what keeps
            // exp(log(q)) == q well-typed.
            //
            // DIMENSIONLESS is NOT accepted as a tolerant alias: it is a
            // SPECIFIC dimension (the zero exponent vector), not a wildcard, so
            // admitting it would re-open the hole PRD #5747 decision D11 closed
            // for this family. A bare radian rotation vector is spelled
            // `1.5708rad` / `90deg`, not `1.5708`.
            if dim != DimensionVector::ANGLE {
                return Some(Value::Undef);
            }
            // Below this gate the arithmetic is unchanged: `Value::angle`'s SI
            // contract is radians, which is exactly what the sqrt / sin / cos
            // of the half-angle already assume. This is a type gate, not a
            // numerics change.
            let vx = comps[0];
            let vy = comps[1];
            let vz = comps[2];
            if !vx.is_finite() || !vy.is_finite() || !vz.is_finite() {
                return Some(Value::Undef);
            }
            // exp(omega) = quaternion (cos(|omega|/2), sin(|omega|/2)/|omega| * omega)
            // For |omega| ≈ 0, return identity (sin(half)/angle → 1/2 limit, but we
            // shortcut to avoid 0/0).
            let angle = (vx * vx + vy * vy + vz * vz).sqrt();
            const EPS: f64 = 1e-12;
            if angle < EPS {
                return Some(Value::Orientation {
                    w: 1.0,
                    x: 0.0,
                    y: 0.0,
                    z: 0.0,
                });
            }
            let half = angle / 2.0;
            let s = half.sin() / angle;
            sanitize_value(
                normalize_quaternion(half.cos(), s * vx, s * vy, s * vz).unwrap_or(Value::Undef),
            )
        }
        "orient_axis_angle" => axis_angle_orientation(args),

        _ => return None,
    })
}

/// The unit quaternion turning by `args[1]` about the Direction `args[0]`:
/// `orient_axis_angle`'s whole evaluation, shared with `rotation_about` /
/// `c2_about` so their rotation part is that builtin's exactly. `Value::Undef`
/// for anything [`ORIENT_AXIS_ANGLE_PARAMS`] or the angle read rejects.
pub(crate) fn axis_angle_orientation(args: &[Value]) -> Value {
    let Ok([[ax, ay, az]]) = classify_direction_args(args, &ORIENT_AXIS_ANGLE_PARAMS) else {
        return Value::Undef;
    };
    let theta = match trig_input(&args[1]) {
        Some(t) => t,
        None => return Value::Undef,
    };
    let half = theta / 2.0;
    let c = half.cos();
    let s = half.sin();
    normalize_quaternion(c, s * ax, s * ay, s * az).unwrap_or(Value::Undef)
}

/// The call shape of a Direction-typed orientation constructor: its arity and
/// the names of its leading Direction parameters, in argument order. The eval
/// arms and [`diagnose`] read the same constant, so the gate and the diagnostic
/// cannot disagree; the names are the compiler's slot names for the same
/// builtins.
struct DirectionParams<const N: usize> {
    arity: usize,
    names: [&'static str; N],
}

impl<const N: usize> DirectionParams<N> {
    /// Fails const evaluation unless every named Direction parameter fits in
    /// the arity, so [`classify_direction_args`] reads all `N` of them.
    const fn new(arity: usize, names: [&'static str; N]) -> Self {
        assert!(
            N <= arity,
            "DirectionParams: more Direction parameter names than the arity"
        );
        Self { arity, names }
    }
}

const ORIENT_AXIS_ANGLE_PARAMS: DirectionParams<1> = DirectionParams::new(2, ["axis"]);

const ORIENT_LOOK_AT_PARAMS: DirectionParams<2> = DirectionParams::new(2, ["forward", "up"]);

const ORIENT_BASIS_PARAMS: DirectionParams<3> =
    DirectionParams::new(3, ["x_axis", "y_axis", "z_axis"]);

/// Why a Direction-typed orientation constructor could not read its
/// Direction arguments.
enum DirectionArgFault {
    /// The argument count is not the builtin's arity. Nothing diagnoses it, so
    /// the call is a silent `Undef`, as `orient_exp`'s shape errors are.
    WrongArity,
    /// An argument at a Direction position is already `Undef`; its cause was
    /// diagnosed where it arose (direction-typing PRD C11), e.g. `dir(0, 0, 0)`.
    UndefArgument,
    NotADirection {
        param: &'static str,
        error: DecodeDirectionError,
    },
}

/// The components of the call's leading Direction arguments, or the first
/// fault in argument order.
fn classify_direction_args<const N: usize>(
    args: &[Value],
    params: &DirectionParams<N>,
) -> Result<[[f64; 3]; N], DirectionArgFault> {
    if args.len() != params.arity {
        return Err(DirectionArgFault::WrongArity);
    }
    let mut components = [[0.0; 3]; N];
    for ((slot, arg), param) in components.iter_mut().zip(args).zip(params.names) {
        if matches!(arg, Value::Undef) {
            return Err(DirectionArgFault::UndefArgument);
        }
        let direction = decode_direction(arg)
            .map_err(|error| DirectionArgFault::NotADirection { param, error })?;
        *slot = direction.components();
    }
    Ok(components)
}

/// The unit quaternion of the rotation whose matrix columns are `xc`, `yc`
/// and `zc` (Shepperd's method). `None` unless all three are finite, unit,
/// mutually orthogonal and right-handed, each to 1e-6: some callers pass
/// computed triples rather than Directions, so every guard stays here.
pub(crate) fn orientation_from_basis(xc: [f64; 3], yc: [f64; 3], zc: [f64; 3]) -> Option<Value> {
    if xc
        .iter()
        .chain(yc.iter())
        .chain(zc.iter())
        .any(|v| !v.is_finite())
    {
        return None;
    }
    let tol = 1e-6;
    let mag_x = vecmath::norm3(xc);
    let mag_y = vecmath::norm3(yc);
    let mag_z = vecmath::norm3(zc);
    if (mag_x - 1.0).abs() > tol || (mag_y - 1.0).abs() > tol || (mag_z - 1.0).abs() > tol {
        return None;
    }
    let dot_xy = xc[0] * yc[0] + xc[1] * yc[1] + xc[2] * yc[2];
    let dot_xz = xc[0] * zc[0] + xc[1] * zc[1] + xc[2] * zc[2];
    let dot_yz = yc[0] * zc[0] + yc[1] * zc[1] + yc[2] * zc[2];
    if dot_xy.abs() > tol || dot_xz.abs() > tol || dot_yz.abs() > tol {
        return None;
    }
    // Right-handedness via the scalar triple product (determinant).
    let det = xc[0] * (yc[1] * zc[2] - yc[2] * zc[1])
        + xc[1] * (yc[2] * zc[0] - yc[0] * zc[2])
        + xc[2] * (yc[0] * zc[1] - yc[1] * zc[0]);
    if (det - 1.0).abs() > tol {
        return None;
    }
    let r00 = xc[0];
    let r01 = yc[0];
    let r02 = zc[0];
    let r10 = xc[1];
    let r11 = yc[1];
    let r12 = zc[1];
    let r20 = xc[2];
    let r21 = yc[2];
    let r22 = zc[2];
    let trace = r00 + r11 + r22;
    let (w, x, y, z) = if trace > 0.0 {
        let s = (trace + 1.0).sqrt() * 2.0;
        (0.25 * s, (r21 - r12) / s, (r02 - r20) / s, (r10 - r01) / s)
    } else if r00 > r11 && r00 > r22 {
        let s = (1.0 + r00 - r11 - r22).sqrt() * 2.0;
        ((r21 - r12) / s, 0.25 * s, (r01 + r10) / s, (r02 + r20) / s)
    } else if r11 > r22 {
        let s = (1.0 - r00 + r11 - r22).sqrt() * 2.0;
        ((r02 - r20) / s, (r01 + r10) / s, 0.25 * s, (r12 + r21) / s)
    } else {
        let s = (1.0 - r00 - r11 + r22).sqrt() * 2.0;
        ((r10 - r01) / s, (r02 + r20) / s, (r12 + r21) / s, 0.25 * s)
    };
    normalize_quaternion(w, x, y, z)
}

/// Normalize a quaternion (w, x, y, z) to a unit `Value::Orientation`, by the
/// one rule `vecmath::quat_normalize`: `None` for a non-finite component, an
/// overflowing |q|^2, or |q| at or below the direction degeneracy floor.
pub(crate) fn normalize_quaternion(w: f64, x: f64, y: f64, z: f64) -> Option<Value> {
    vecmath::quat_normalize([w, x, y, z]).map(|[w, x, y, z]| Value::Orientation { w, x, y, z })
}

/// Create an elementary rotation quaternion for a single axis.
fn elementary_rotation_quat(axis: usize, angle: f64) -> (f64, f64, f64, f64) {
    let half = angle / 2.0;
    let c = half.cos();
    let s = half.sin();
    match axis {
        0 => (c, s, 0.0, 0.0),
        1 => (c, 0.0, s, 0.0),
        2 => (c, 0.0, 0.0, s),
        _ => unreachable!(
            "elementary_rotation_quat called with axis > 2 — axes always come from orient_euler match"
        ),
    }
}

/// Shared constructor for the `E_RotationVectorDimension` diagnostic.
///
/// The token, the severity and the migration advice are stated ONCE here and
/// reused by BOTH arms that reject a wrong-dimension rotation vector —
/// `orientation::diagnose`'s `orient_exp` arm and `geometry::diagnose`'s
/// `transform_exp` arm. They previously carried independently written string
/// literals whose only cross-module pin was the CLI tests' bare
/// `contains("E_RotationVectorDimension")`, which would have stayed green while
/// the two drifted apart in wording or recommended fix.
///
/// `field` selects the noun phrase: `None` for a bare rotation-vector argument
/// (`orient_exp`), `Some("angular")` for a `Twist` half (`transform_exp`).
///
/// The advice deliberately shows a WHOLE rotation vector with EVERY component
/// dimensioned, rather than a lone `1.5708rad`. Following the lone-component
/// form literally yields the half-migrated `vec3(0, 0, 1.5708rad)` — a
/// MIXED-dimension container that `construct::eval_vec` collapses to
/// `Value::Undef` *before* `orient_exp` / `transform_exp` is ever called, so
/// this classifier never sees it and the call fails the old silent way (bare
/// `undef`, `reify eval` exit 0). That is the exact failure mode this
/// diagnostic exists to remove, so the advice must not steer users into it.
/// Pinned end-to-end by `cli_orientation_rotvec_dimension`'s
/// `eval_recommended_migration_spelling_succeeds`.
pub(crate) fn rotation_vector_dimension_error(
    builtin: &str,
    field: Option<&str>,
    got: DimensionVector,
) -> reify_core::Diagnostic {
    let subject = match field {
        Some(f) => format!("a Twist whose `{f}` half carries"),
        None => "a rotation vector with".to_string(),
    };
    reify_core::Diagnostic::error(format!(
        "E_RotationVectorDimension: {builtin} expects {subject} ANGLE dimension \
         (rad); got {got}. A rotation vector is axis * angle, so spell every \
         component as a dimensioned literal: `vec3(0rad, 0rad, 1.5708rad)` / \
         `vec3(0deg, 0deg, 90deg)`"
    ))
    .with_code(reify_core::DiagnosticCode::DimensionedArgRejected)
}

/// Pure classifier (post-`Value::Undef` hook) for orientation-builtin calls,
/// mirroring `tolerancing::diagnose` / `geometry::diagnose` / `stackup::diagnose`.
/// `reify-expr`'s `FunctionCall` arm calls this (re-exported as
/// `orientation_diagnose`) when a stdlib builtin returns `Value::Undef`, and
/// pushes any returned `Diagnostic` into the `EvalContext` runtime sink so
/// `reify eval` can print it and exit non-zero.
///
/// Two families are diagnosed.
///
/// `orient_axis_angle`, `orient_look_at` and `orient_basis` report an argument
/// at a Direction position that is not a Direction, through the same
/// [`classify_direction_args`] and `DirectionParams` consts their eval arms
/// read, so the gate and the diagnostic cannot drift. The static Direction slot
/// already rejects every vector it can see; this arm covers what reaches eval
/// anyway. The fault is an `Error` with
/// [`reify_core::DiagnosticCode::ArgTypeMismatch`], the code the static slot
/// gives the same rejection reason (ruling A7). An `Undef` argument, the wrong
/// arity, and valid Directions whose geometry fails (forward ∥ up, a
/// non-orthogonal or left-handed basis) stay silent, so none is misattributed
/// to a type fault.
///
/// `orient_exp` is diagnosed for its one user-correctable failure cause: a
/// rotation vector whose components carry the wrong dimension.
/// A rotation vector is `axis * angle`, so it carries ANGLE (#6080) — the exact
/// dimension `orient_log` emits, which is what keeps `exp(log(q)) == q`
/// well-typed. `DIMENSIONLESS` used to be the accepted spelling and is now
/// rejected like any other wrong dimension, so this diagnostic is the migration
/// mechanism for that breaking change: it names the offending dimension instead
/// of leaving a bare `undef` behind.
///
/// Severity is `Error` (so `reify eval` exits 1), per #6126's 2026-08-19
/// amendment via esc-6080-6, and the diagnostic carries
/// [`reify_core::DiagnosticCode::DimensionedArgRejected`] — the shipped code
/// for a `Severity::Error` runtime dimension rejection of a positional
/// argument, REUSED rather than joined by a new variant. BINDING ruling A7
/// (Leo, 2026-08-30, esc-5791-3) settles that one rejection REASON gets one
/// code, so this arm joins `geometry::diagnose`'s three converged DIMENSION
/// arms rather than standing outside them. The `E_RotationVectorDimension`
/// token still rides in the message text: it names the specific fault within
/// that reason, which is finer-grained than the code.
///
/// The message itself is built by `rotation_vector_dimension_error`, shared
/// with `geometry::diagnose`'s `transform_exp` arm so the token, the severity
/// and the recommended fix cannot drift between the two.
///
/// For `orient_exp` it returns `None` for a shape error (wrong arity,
/// non-container argument, non-3d vector, mixed component dimensions), which
/// keeps its existing silent-`Undef` behaviour so a shape error is never
/// misattributed as a dimension error — the same restraint `geometry::diagnose`
/// documents. Any other name returns `None`.
pub fn diagnose(name: &str, args: &[Value]) -> Option<reify_core::Diagnostic> {
    match name {
        "orient_exp" => {
            if args.len() != 1 {
                return None;
            }
            // `tensor_components_f64` returns `None` for every shape error —
            // including a MIXED-dimension container, and including the
            // already-collapsed `Value::Undef` a half-migrated
            // `vec3(0, 0, 1.5708rad)` arrives as. Those stay silent on purpose:
            // an arbitrary upstream `Undef` must never be misattributed to a
            // rotation-vector dimension error. See
            // `rotation_vector_dimension_error`'s note on why the advice text
            // steers users away from producing one.
            let (comps, dim) = tensor_components_f64(&args[0])?;
            if comps.len() != 3 || dim == DimensionVector::ANGLE {
                return None;
            }
            Some(rotation_vector_dimension_error("orient_exp", None, dim))
        }
        "orient_axis_angle" => direction_arg_diagnostic(
            name,
            classify_direction_args(args, &ORIENT_AXIS_ANGLE_PARAMS),
        ),
        "orient_look_at" => {
            direction_arg_diagnostic(name, classify_direction_args(args, &ORIENT_LOOK_AT_PARAMS))
        }
        "orient_basis" => {
            direction_arg_diagnostic(name, classify_direction_args(args, &ORIENT_BASIS_PARAMS))
        }
        _ => None,
    }
}

/// The diagnostic for `builtin`'s Direction-argument classification: `None`
/// unless it found a non-Direction.
fn direction_arg_diagnostic<const N: usize>(
    builtin: &str,
    classified: Result<[[f64; 3]; N], DirectionArgFault>,
) -> Option<reify_core::Diagnostic> {
    match classified {
        Err(DirectionArgFault::NotADirection { param, error }) => {
            Some(non_direction_diagnostic(builtin, param, error))
        }
        Ok(_) | Err(DirectionArgFault::WrongArity | DirectionArgFault::UndefArgument) => None,
    }
}

/// The Error `ArgTypeMismatch` for a non-Direction at `builtin`'s `param`. The
/// message reuses [`DecodeDirectionError`]'s Display, so the wording and the
/// shared `dir(x, y, z)` hint have one home for every Direction-taking
/// builtin's eval-time check.
pub(crate) fn non_direction_diagnostic(
    builtin: &str,
    param: &str,
    error: DecodeDirectionError,
) -> reify_core::Diagnostic {
    reify_core::Diagnostic::error(format!("{builtin}: {param}: {error}"))
        .with_code(reify_core::DiagnosticCode::ArgTypeMismatch)
}

#[cfg(test)]
mod tests;
