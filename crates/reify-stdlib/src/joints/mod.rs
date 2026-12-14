use std::collections::BTreeMap;

use reify_core::{Diagnostic, DimensionVector};
use reify_ir::arg_acceptance::ArgRejection;
use reify_ir::{Value, decode_direction, quaternion_is_finite};

use crate::dynamics::spatial::SpatialVector6;
use crate::helpers::trig_input;
use crate::orientation::normalize_quaternion;

mod joint;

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
            // cos-angle units because both axes are unit.  Rationale and
            // FP-tolerance discussion live on `unit_axes_xy_from_planar_map`
            // (single source of truth; see also docs/prds/v0_2/per-purpose-tolerance.md).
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
        // `transform_at(joint, motion_var?)` — evaluate a joint's rigid-body Transform.
        //
        // Arity:
        //   0 args           → Undef (no joint arg)
        //   1 arg (fixed)    → identity Transform (canonical 0-DOF ergonomic form, task 2688)
        //   1 arg (non-fixed) → Undef (other kinds need a real motion variable)
        //   2 args           → per-kind Transform (chain-machinery path, all kinds)
        //   3+ args          → Undef (arity error)
        "transform_at" => {
            // 1-arg form is accepted for fixed joints only (0-DOF: identity Transform,
            // no motion variable). 0-arg and 3+-arg calls always return Undef.
            // 2-arg form (the chain-machinery path) falls through unchanged.
            if args.is_empty() || args.len() > 2 {
                return Some(Value::Undef);
            }
            let map = match &args[0] {
                Value::Map(m) => m,
                _ => return Some(Value::Undef),
            };
            let kind = match map.get(&Value::String("kind".to_string())) {
                Some(Value::String(s)) => s.as_str(),
                _ => return Some(Value::Undef),
            };
            // 1-arg form: only valid for the 0-DOF fixed joint. All other kinds need
            // a real motion variable (length, angle, orientation, list, etc.) and
            // return Undef when called with 1 arg. The 2-arg form falls through to
            // the per-kind match below unchanged (task 2688).
            if args.len() == 1 {
                return Some(if kind == "fixed" {
                    crate::geometry::transform_identity()
                } else {
                    Value::Undef
                });
            }
            // PRD §7.2: compute the per-kind motion transform first; apply origin ∘ motion
            // ONCE below, outside all per-kind arms, so every consumer inherits the offset
            // without duplicating the compose logic. Arms are unchanged — each produces a
            // Value::Transform on success or escapes via `return Some(Value::Undef)` on error.
            let motion = match kind {
                "prismatic" | "revolute" => transform_at_simple_joint(kind, map, &args[1]),
                // 0-DOF fixed joint: the canonical user form is now `transform_at(fixed_joint)`
                // (1-arg, task 2688); this 2-arg arm is the chain-machinery path used by
                // `chain_transform` → `value_for_joint` → `transform_at(joint, value)`.
                // Returns the identity Transform when the second arg is a
                // numeric/dimensioned scalar (Real, Int, or Scalar of any dimension).
                // Returns Undef when the second arg is Undef (Undef propagation) OR any
                // non-numeric variant (String, List, Map, Vector, Bool, etc.).
                // Type/dimension of the numeric second arg is otherwise irrelevant — a
                // 0-DOF joint has no motion variable. Mirrors the type-checking discipline
                // of every other transform_at arm (task 2687).
                //
                // NaN/Inf values are intentionally accepted (unlike sibling arms which
                // enforce is_finite() on the motion variable) because the motion variable
                // is unused for a 0-DOF joint — NaN/Inf never propagates into the identity
                // Transform output. A finiteness guard would be a no-op here and is left
                // out for clarity.
                "fixed" => {
                    if args[1].is_undef() {
                        return Some(Value::Undef);
                    }
                    // Tightened contract (task 2687): a 0-DOF joint has no motion
                    // variable, but the second arg must still be a numeric/dimensioned
                    // scalar so that upstream type errors (e.g. a String accidentally
                    // reaching this call) propagate as Undef instead of being absorbed
                    // into a well-formed identity Transform.
                    if !matches!(
                        &args[1],
                        Value::Real(_) | Value::Int(_) | Value::Scalar { .. }
                    ) {
                        return Some(Value::Undef);
                    }
                    crate::geometry::transform_identity()
                }
                // 3-DOF planar joint: motion_vars is a Value::List of 3 elements
                // [x_length, y_length, theta_angle].
                // Composition: T_planar = T_x · T_y · T_theta (left-to-right),
                // matching the chain_transform convention in loop_closure.rs.
                // See docs/prds/v0_2/kinematic-constraints.md §"Decomposition plan"
                // task 6 for the canonical composition order (used by the
                // analytic-Jacobian follow-up task).
                "planar" => {
                    let items = match &args[1] {
                        Value::List(v) if v.len() == 3 => v.clone(),
                        _ => return Some(Value::Undef),
                    };
                    // Extract x (metres), y (metres), theta (radians).
                    let x = match length_input(&items[0]) {
                        Ok(Some(v)) => v,
                        Ok(None) | Err(_) => return Some(Value::Undef),
                    };
                    let y = match length_input(&items[1]) {
                        Ok(Some(v)) => v,
                        Ok(None) | Err(_) => return Some(Value::Undef),
                    };
                    let theta = match trig_input(&items[2]) {
                        Some(v) => v,
                        None => return Some(Value::Undef),
                    };
                    // Defense-in-depth: helpers already enforce finiteness for
                    // Scalar/Real branches; Int yields finite f64 by construction.
                    if !x.is_finite() || !y.is_finite() || !theta.is_finite() {
                        return Some(Value::Undef);
                    }
                    // Extract and unit-normalise axis_x and axis_y from the joint Map.
                    let (unit_x, unit_y) = match unit_axes_xy_from_planar_map(map) {
                        Some(axes) => axes,
                        None => return Some(Value::Undef),
                    };
                    let [ux, uy, uz] = unit_x;
                    let [vx, vy, vz] = unit_y;
                    // Plane normal n = unit_x × unit_y (cross product).
                    let (nx, ny, nz) = (uy * vz - uz * vy, uz * vx - ux * vz, ux * vy - uy * vx);
                    // T_x: pure translation x * unit_axis_x
                    let t_x = Value::Transform {
                        rotation: Box::new(Value::Orientation {
                            w: 1.0,
                            x: 0.0,
                            y: 0.0,
                            z: 0.0,
                        }),
                        translation: Box::new(Value::Vector(vec![
                            Value::length(x * ux),
                            Value::length(x * uy),
                            Value::length(x * uz),
                        ])),
                    };
                    // T_y: pure translation y * unit_axis_y
                    let t_y = Value::Transform {
                        rotation: Box::new(Value::Orientation {
                            w: 1.0,
                            x: 0.0,
                            y: 0.0,
                            z: 0.0,
                        }),
                        translation: Box::new(Value::Vector(vec![
                            Value::length(y * vx),
                            Value::length(y * vy),
                            Value::length(y * vz),
                        ])),
                    };
                    // T_theta: pure rotation by theta about the plane normal.
                    let t_theta = Value::Transform {
                        rotation: Box::new(axis_angle_quaternion(nx, ny, nz, theta)),
                        translation: Box::new(Value::Vector(vec![
                            Value::length(0.0),
                            Value::length(0.0),
                            Value::length(0.0),
                        ])),
                    };
                    // Compose: T_x · T_y · T_theta (left-to-right).
                    let t_xy = crate::eval_builtin("transform_compose", &[t_x, t_y]);
                    if t_xy.is_undef() {
                        return Some(Value::Undef);
                    }
                    let t_planar = crate::eval_builtin("transform_compose", &[t_xy, t_theta]);
                    if t_planar.is_undef() {
                        return Some(Value::Undef);
                    }
                    t_planar
                }
                // 3-DOF spherical joint: motion variable is `Value::Orientation`
                // (a unit quaternion). Per PRD task 4 design decision, the user
                // constructs the quaternion via `orient_axis_angle` /
                // `orient_euler` / `orient_quaternion` before calling
                // `transform_at`; the spherical arm renormalises via
                // `normalize_quaternion` as defence-in-depth against hand-built
                // `Value::Orientation` carrying non-unit components. The result
                // is `Value::Transform { rotation = normalised_q, translation = 0 }`.
                //
                // Non-`Value::Orientation` inputs (Undef, Real, Vector, List,
                // bare Map, etc.) fall through to Undef. The same Undef applies
                // when `quaternion_is_finite` rejects NaN/Inf components or
                // `normalize_quaternion` rejects a zero-norm quaternion (the
                // latter is documented at orientation.rs:560).
                "spherical" => {
                    let (w, x, y, z) = match &args[1] {
                        Value::Orientation { w, x, y, z } => (*w, *x, *y, *z),
                        _ => return Some(Value::Undef),
                    };
                    if !quaternion_is_finite(w, x, y, z) {
                        return Some(Value::Undef);
                    }
                    let rotation = match normalize_quaternion(w, x, y, z) {
                        Some(q) => q,
                        None => return Some(Value::Undef),
                    };
                    Value::Transform {
                        rotation: Box::new(rotation),
                        translation: Box::new(Value::Vector(vec![
                            Value::length(0.0),
                            Value::length(0.0),
                            Value::length(0.0),
                        ])),
                    }
                }
                // 2-DOF cylindrical joint: motion variable is a 2-element
                // `Value::List` of `[Length, Angle]` (translation distance,
                // rotation angle). List-only mirrors the planar arm — Reify
                // `[a, b]` literals lower to `Value::List`.
                //
                // Composition rationale (single-step construction): translation
                // along axis n and rotation about the same axis n commute in
                // SE(3) — for any d, θ, R(n, θ)·(d·n) = d·n (rotation about an
                // axis preserves vectors along that axis). So `T_p` (translation
                // d·n, identity rotation) and `T_r` (rotation R(n, θ), zero
                // translation) compose to the same result regardless of order:
                // {rotation = R(n, θ), translation = d·n}. We build that result
                // directly, avoiding the round-trip through `transform_compose`
                // and the floating-point drift it would introduce.
                "cylindrical" => {
                    let [nax, nay, naz] = match unit_axis_from_map(map) {
                        Some(a) => a,
                        None => return Some(Value::Undef),
                    };
                    let (dist, theta) = match cylindrical_motion_vars(&args[1]) {
                        Some(pair) => pair,
                        None => return Some(Value::Undef),
                    };
                    // Defense-in-depth: cylindrical_motion_vars uses
                    // length_input/trig_input which already reject non-finite,
                    // but mirror the prismatic/revolute arms for symmetry.
                    if !dist.is_finite() || !theta.is_finite() {
                        return Some(Value::Undef);
                    }
                    let rotation = axis_angle_quaternion(nax, nay, naz, theta);
                    let translation = Value::Vector(vec![
                        Value::length(dist * nax),
                        Value::length(dist * nay),
                        Value::length(dist * naz),
                    ]);
                    Value::Transform {
                        rotation: Box::new(rotation),
                        translation: Box::new(translation),
                    }
                }
                "coupling" => {
                    // Extract the three coupling-payload fields (kind already matched
                    // above) with explicit guards. A Map built by a trusted `couple`
                    // call always has them, but hand-built Maps used in tests or future
                    // serialisation paths may not.
                    let (parent, parent_map) = match map.get(&Value::String("parent".to_string())) {
                        Some(parent @ Value::Map(pm)) => (parent, pm),
                        _ => return Some(Value::Undef),
                    };
                    let ratio_f64 = match map.get(&Value::String("ratio".to_string())) {
                        Some(Value::Real(r)) => *r,
                        _ => return Some(Value::Undef),
                    };
                    // Defense-in-depth: a hand-built coupling Map could carry
                    // Value::Real(NaN) or Value::Real(Inf). `couple` rejects these at
                    // construction via `ratio_input`, but `transform_at` should not rely
                    // on the constructor. Symmetric with the parent-kind / offset / v_si
                    // guards below.
                    if !ratio_f64.is_finite() {
                        return Some(Value::Undef);
                    }
                    let offset_si = match map.get(&Value::String("offset".to_string())) {
                        Some(Value::Scalar { si_value, .. }) => *si_value,
                        _ => return Some(Value::Undef),
                    };
                    // Validate the stored parent kind — defense-in-depth against
                    // hand-built Map fixtures with invalid parent kinds. The kind picks
                    // the coupled value's dimension below; the recursive `transform_at`
                    // call re-dispatches on it.
                    let parent_kind = match parent_map.get(&Value::String("kind".to_string())) {
                        Some(Value::String(s))
                            if matches!(s.as_str(), "prismatic" | "revolute") =>
                        {
                            s.as_str()
                        }
                        _ => return Some(Value::Undef),
                    };
                    // Extract v_si from args[1] via dimension-appropriate helper;
                    // both helpers reject wrong-dim Scalars and non-finite values.
                    let v_si = if parent_kind == "prismatic" {
                        match length_input(&args[1]) {
                            Ok(Some(d)) => d,
                            Ok(None) | Err(_) => return Some(Value::Undef),
                        }
                    } else {
                        match trig_input(&args[1]) {
                            Some(t) => t,
                            None => return Some(Value::Undef),
                        }
                    };
                    // Defense-in-depth: length_input/trig_input already reject
                    // non-finite v; this guard mirrors the prismatic/revolute arms.
                    if !v_si.is_finite() {
                        return Some(Value::Undef);
                    }
                    // Derive the coupled motion variable: ratio * v + offset
                    let coupled_si = ratio_f64 * v_si + offset_si;
                    if !coupled_si.is_finite() {
                        return Some(Value::Undef);
                    }
                    let coupled_value = if parent_kind == "prismatic" {
                        Value::length(coupled_si)
                    } else {
                        Value::angle(coupled_si)
                    };
                    // Re-drive the parent through the one `transform_at` primitive every
                    // consumer uses, so the coupling inherits the parent's mount (task 7187).
                    // `parent` is the copy `couple` captured: a relate-solved mount written
                    // into the parent's cell after eval does not reach it (#7194).
                    // Depth 1: the kind guard above admits only prismatic/revolute parents.
                    crate::eval_builtin("transform_at", &[parent.clone(), coupled_value])
                }
                _ => Value::Undef,
            };
            // PRD §7.2: pre-compose origin ∘ motion uniformly, ONCE, outside all
            // per-kind arms. None → return motion verbatim (byte-identical to pre-change,
            // PRD §7.4). Some → origin ∘ motion via the typed compose_transforms helper
            // (propagates Undef / dimension errors automatically).
            match map.get(&Value::String("origin".to_string())) {
                None => motion,
                Some(origin) => {
                    if motion.is_undef() {
                        Value::Undef
                    } else {
                        crate::geometry::compose_transforms(origin, &motion)
                    }
                }
            }
        }
        "couple" => {
            // Validate arg count: 2 or 3
            if args.len() != 2 && args.len() != 3 {
                return Some(Value::Undef);
            }
            // Validate parent: must be a Map with kind in {"prismatic", "revolute"}
            let parent_map = match &args[0] {
                Value::Map(m) => m,
                _ => return Some(Value::Undef),
            };
            let parent_kind = match parent_map.get(&Value::String("kind".to_string())) {
                Some(Value::String(s)) => s.as_str(),
                _ => return Some(Value::Undef),
            };
            let is_prismatic = match parent_kind {
                "prismatic" => true,
                "revolute" => false,
                // Rejects "coupling" and any other kind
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

        "joint_axis" => {
            if args.len() != 1 {
                return Some(Value::Undef);
            }
            // Returns the axis as stored at construction: the joint's unit
            // Direction, exactly as passed to `prismatic`/`revolute`.
            match &args[0] {
                Value::Map(m) => m
                    .get(&Value::String("axis".to_string()))
                    .cloned()
                    .unwrap_or(Value::Undef),
                _ => Value::Undef,
            }
        }
        "joint_range" => {
            if args.len() != 1 {
                return Some(Value::Undef);
            }
            match &args[0] {
                Value::Map(m) => m
                    .get(&Value::String("range".to_string()))
                    .cloned()
                    .unwrap_or(Value::Undef),
                _ => Value::Undef,
            }
        }
        "joint_ratio" => {
            // Returns the ratio stored in a coupling Map, or Undef for any other
            // input (including prismatic/revolute joints which have no ratio key).
            if args.len() != 1 {
                return Some(Value::Undef);
            }
            match &args[0] {
                Value::Map(m) => m
                    .get(&Value::String("ratio".to_string()))
                    .cloned()
                    .unwrap_or(Value::Undef),
                _ => Value::Undef,
            }
        }
        "joint_offset" => {
            // Returns the offset stored in a coupling Map, or Undef for any other
            // input (including prismatic/revolute joints which have no offset key).
            if args.len() != 1 {
                return Some(Value::Undef);
            }
            match &args[0] {
                Value::Map(m) => m
                    .get(&Value::String("offset".to_string()))
                    .cloned()
                    .unwrap_or(Value::Undef),
                _ => Value::Undef,
            }
        }
        "joint_jacobian" => {
            // Jacobian column for a joint — the `JacobianColumn` nominal type
            // (dpose/dq, NOT a Twist / spatial velocity), returned as
            // `Map { "angular": Vector3<DIMENSIONLESS>, "linear": Vector3<DIMENSIONLESS> }`.
            //
            // Per-kind formula (constant w.r.t. the motion variable for v0.1
            // single-DOF joints):
            //   prismatic → angular=[0,0,0], linear=axis_unit
            //   revolute  → angular=axis_unit, linear=[0,0,0]
            //   coupling  → ratio * parent_jacobian (component-wise).
            //   fixed     → zero column placeholder (0-DOF joint).
            //   planar    → zero column placeholder (3-DOF deferred); the
            //               per-DOF wrench contributions are NOT yet computed
            //               by `chain_jacobian_fd` either: `value_for_joint`
            //               returns None for planar, so chain Jacobians for
            //               planar chains currently return None too. Deferred
            //               to PRD v0.2 kinematic task 2 (taskmaster #2670 —
            //               "FD fallback for multi-DOF kinds").
            //
            // For multi-DOF joints (fixed, planar) the returned column is zero
            // rather than Undef: callers expecting a { angular, linear } Map get a
            // well-formed result. Do NOT assume a non-zero result for planar joints
            // or that chain_jacobian_fd succeeds for chains containing planar.
            //
            // Validation mirrors `transform_at`'s coupling arm: parent kind must
            // be prismatic/revolute (no nested couplings), ratio must be a
            // finite `Value::Real`, axis must be a non-zero finite Vector3.
            if args.len() != 1 {
                return Some(Value::Undef);
            }
            joint_jacobian_value(&args[0])
        }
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

/// Compute the SE(3) twist column for a joint Map.
///
/// Returns `Value::Map` on success, `Value::Undef` on any validation failure.
///
/// The coupling arm calls this recursively on its parent; termination is
/// guaranteed because `couple` rejects coupling parents at construction and the
/// nested-coupling guard inside this helper rejects any hand-built fixture
/// that violates the invariant.
fn joint_jacobian_value(value: &Value) -> Value {
    let map = match value {
        Value::Map(m) => m,
        _ => return Value::Undef,
    };
    let kind = match map.get(&Value::String("kind".to_string())) {
        Some(Value::String(s)) => s.as_str(),
        _ => return Value::Undef,
    };
    match kind {
        "prismatic" => {
            let [nax, nay, naz] = match unit_axis_from_map(map) {
                Some(a) => a,
                None => return Value::Undef,
            };
            make_jacobian([0.0, 0.0, 0.0], [nax, nay, naz])
        }
        "revolute" => {
            let [nax, nay, naz] = match unit_axis_from_map(map) {
                Some(a) => a,
                None => return Value::Undef,
            };
            make_jacobian([nax, nay, naz], [0.0, 0.0, 0.0])
        }
        // 0-DOF fixed joint: zero twist column — design decision.
        // Strictly a 0-DOF joint has a 6×0 Jacobian (zero columns), but the v0.1
        // single-DOF convention returns one Map per joint. Returning a zero-magnitude
        // column preserves the uniform `{ angular, linear }` shape across all kinds,
        // is semantically valid (no motion variable contributes any twist), and keeps
        // the existing drift-guard tests simple.
        "fixed" => make_jacobian([0.0, 0.0, 0.0], [0.0, 0.0, 0.0]),
        // 3-DOF planar joint: returns a `Value::List` of three analytic twist
        // columns (one per DOF) in `JointValue::Planar([x, y, theta])` storage
        // order — element [0] is the ∂x DOF column (angular=0, linear=unit_x),
        // element [1] is the ∂y DOF column (angular=0, linear=unit_y), and
        // element [2] is the ∂θ DOF column (angular=plane_normal, linear=0),
        // where plane_normal = unit_x × unit_y (the joint's plane orientation).
        //
        // Mirrors the per-DOF List shape of the `"cylindrical"` arm below.
        // KCC-γ (PRD §5.3) folds in the §2.1 δ residual via this analytic-J
        // seam; SE(3) adjoint transport into the chain origin is handled by
        // `chain_jacobian_fd` until KCC-θ/ι compose the per-joint columns
        // analytically.
        "planar" => {
            let (unit_x, unit_y) = match unit_axes_xy_from_planar_map(map) {
                Some(pair) => pair,
                None => return Value::Undef,
            };
            // plane_normal = unit_x × unit_y (cross product).
            // Perpendicularity is guaranteed by `unit_axes_xy_from_planar_map`
            // (rejects parallel axes), so plane_normal is unit-norm up to
            // floating-point precision (no renormalisation needed).
            let plane_normal = [
                unit_x[1] * unit_y[2] - unit_x[2] * unit_y[1],
                unit_x[2] * unit_y[0] - unit_x[0] * unit_y[2],
                unit_x[0] * unit_y[1] - unit_x[1] * unit_y[0],
            ];
            let col_x = make_jacobian([0.0, 0.0, 0.0], unit_x);
            let col_y = make_jacobian([0.0, 0.0, 0.0], unit_y);
            let col_theta = make_jacobian(plane_normal, [0.0, 0.0, 0.0]);
            // KCC-γ §11.1 producer-side signal: log that the analytic-J
            // columns are *available* for a multi-DOF joint.  The columns
            // are returned to the caller but the chain Jacobian is still
            // composed via FD inside `chain_jacobian_fd` — KCC-θ/ι will
            // replace that path with SE(3) adjoint transport over these
            // columns.  The `kind` field carries the joint kind so
            // downstream consumers / test captures can filter on it.
            tracing::debug!(
                target: "reify_stdlib::joints",
                kind = kind,
                "joint_jacobian analytic columns available"
            );
            Value::List(vec![col_x, col_y, col_theta])
        }
        // 3-DOF spherical joint: returns a `Value::List` of three analytic
        // angular twist columns (body-frame basis tangents) — one per manifold
        // DOF. Spherical is axis-isotropic (no preferred direction in the
        // joint Map; see `make_spherical` below), so the local-frame Jacobian
        // columns at q = identity are exactly the body-frame basis vectors:
        //   [0] ∂ω_x DOF:  { angular: [1,0,0], linear: [0,0,0] }
        //   [1] ∂ω_y DOF:  { angular: [0,1,0], linear: [0,0,0] }
        //   [2] ∂ω_z DOF:  { angular: [0,0,1], linear: [0,0,0] }
        //
        // Sign convention: the column ordering and positive signs are pinned
        // by the `spherical_analytic_jacobian_matches_transform_log_convention`
        // regression test, which composes a chain `[spherical_joint()]` at
        // q = orient_axis_angle(+Z, +π/4), takes `transform_log` of the
        // resulting Transform, and confirms the twist's angular_z is positive
        // (matching col[2].angular_z = +1.0). This is the convention used by
        // the canonical log/exp round-trip test at geometry.rs:3625; future
        // changes to the analytic Jacobian must preserve it or the Newton
        // solver's residual gradient flips and KCC-γ loops diverge.
        //
        // SE(3) adjoint transport into the chain origin is handled
        // implicitly by `chain_jacobian_fd` (FD fallback) until KCC-θ/ι
        // compose the per-joint columns analytically. The Value::List shape
        // matches the cylindrical and planar arms.
        //
        // Field validation is intentionally minimal: the result is identity
        // (body basis) regardless of the stored range_angle, so a hand-built
        // Map with a missing range_angle still returns the correct columns.
        "spherical" => {
            let col_x = make_jacobian([1.0, 0.0, 0.0], [0.0, 0.0, 0.0]);
            let col_y = make_jacobian([0.0, 1.0, 0.0], [0.0, 0.0, 0.0]);
            let col_z = make_jacobian([0.0, 0.0, 1.0], [0.0, 0.0, 0.0]);
            // KCC-γ §11.1 producer-side signal: log that the analytic-J
            // columns are *available* for a multi-DOF joint.  See the planar
            // arm above for the available-vs-consumed distinction.
            tracing::debug!(
                target: "reify_stdlib::joints",
                kind = kind,
                "joint_jacobian analytic columns available"
            );
            Value::List(vec![col_x, col_y, col_z])
        }
        // 2-DOF cylindrical joint: returns a `Value::List` of two analytic twist
        // columns (one per DOF) — element [0] is the prismatic-DOF column
        // (angular=0, linear=unit_axis) and element [1] is the revolute-DOF
        // column (angular=unit_axis, linear=0). The per-DOF ordering invariant
        // ([0]=prismatic, [1]=revolute) is documented so future analytic-Jacobian
        // composition can rely on it (PRD task 5).
        //
        // The List-of-Maps shape (vs. a single Map) is the per-DOF
        // representation, and it is non-Undef, which the
        // `joint_jacobian_dispatches_for_every_joint_kind` coverage test relies on.
        "cylindrical" => {
            let [nax, nay, naz] = match unit_axis_from_map(map) {
                Some(a) => a,
                None => return Value::Undef,
            };
            let prismatic_col = make_jacobian([0.0, 0.0, 0.0], [nax, nay, naz]);
            let revolute_col = make_jacobian([nax, nay, naz], [0.0, 0.0, 0.0]);
            // KCC-γ §11.1 producer-side signal: log that the analytic-J
            // columns are *available* for a multi-DOF joint.  See the planar
            // arm above for the available-vs-consumed distinction.
            tracing::debug!(
                target: "reify_stdlib::joints",
                kind = kind,
                "joint_jacobian analytic columns available"
            );
            Value::List(vec![prismatic_col, revolute_col])
        }
        "coupling" => {
            let parent_map = match map.get(&Value::String("parent".to_string())) {
                Some(Value::Map(pm)) => pm,
                _ => return Value::Undef,
            };
            let ratio_f64 = match map.get(&Value::String("ratio".to_string())) {
                Some(Value::Real(r)) => *r,
                _ => return Value::Undef,
            };
            if !ratio_f64.is_finite() {
                return Value::Undef;
            }
            // Defense-in-depth: reject nested coupling. `couple` rejects this at
            // construction, but a hand-built Map could carry it. Mirrors
            // `transform_at`'s parent-kind validation.
            match parent_map.get(&Value::String("kind".to_string())) {
                Some(Value::String(s)) if matches!(s.as_str(), "prismatic" | "revolute") => {}
                _ => return Value::Undef,
            }
            // Recurse to the parent's Jacobian (always single-DOF at depth 1).
            let parent_jac = joint_jacobian_value(&Value::Map(parent_map.clone()));
            scale_jacobian(&parent_jac, ratio_f64)
        }
        _ => Value::Undef,
    }
}

/// Motion-subspace matrix S_i for a joint (per Featherstone (2008) §5.1).
///
/// Returns `Some(cols)` where each column is a [`SpatialVector6`] in Featherstone
/// motion-vector ordering `[ω; v]` (angular first, then linear), and `cols.len()`
/// equals the joint's DOF count:
///
/// | kind        | DOF |
/// |-------------|-----|
/// | prismatic   |  1  |
/// | revolute    |  1  |
/// | cylindrical |  2  |
/// | planar      |  3  |
/// | spherical   |  3  |
/// | fixed       |  0  |
///
/// Returns `None` for:
/// - non-Map inputs (e.g. `Value::Real`, `Value::Undef`)
/// - Maps without a `"kind"` string discriminator
/// - unknown/unrecognised joint kinds (e.g. `"sliding"`)
/// - coupling joints (kind `"coupling"`) — out of scope for v0.3; no single
///   motion-subspace exists for derived joints
/// - joints with a missing or malformed axis field (propagated via `?` from
///   [`unit_axis_from_map`])
/// - planar joints with non-perpendicular axes (propagated via `?` from
///   [`unit_axes_xy_from_planar_map`])
///
/// Reference: PRD §5.1 (motion-subspace per joint kind) and §12 Q4 (cylindrical
/// column ordering).
pub(crate) fn motion_subspace_columns(joint: &Value) -> Option<Vec<SpatialVector6>> {
    let map = match joint {
        Value::Map(m) => m,
        _ => return None,
    };
    let kind = match map.get(&Value::String("kind".to_string())) {
        Some(Value::String(s)) => s.as_str(),
        _ => return None,
    };
    match kind {
        // 3-DOF spherical joint: PRD §4.2 — axis-isotropic (no stored axis).
        // Columns are the body-frame basis vectors (pure-angular identity):
        //   col[0] = [e_x; 0] = [1,0,0, 0,0,0]
        //   col[1] = [e_y; 0] = [0,1,0, 0,0,0]
        //   col[2] = [e_z; 0] = [0,0,1, 0,0,0]
        // World-frame transformation is RNEA's responsibility via X_{p→i}.
        // No field validation needed — result is constant w.r.t. range_angle
        // (mirrors the joint_jacobian_value spherical arm pattern).
        "spherical" => Some(vec![
            SpatialVector6::from_angular_linear([1.0, 0.0, 0.0], [0.0; 3]),
            SpatialVector6::from_angular_linear([0.0, 1.0, 0.0], [0.0; 3]),
            SpatialVector6::from_angular_linear([0.0, 0.0, 1.0], [0.0; 3]),
        ]),
        // 3-DOF planar joint: PRD §5.1 — columns are [linear_axis_x, linear_axis_y,
        // angular_normal] where normal = unit_axis_x × unit_axis_y (cross product).
        // Ordering matches the `transform_at` planar motion-var order [x, y, theta].
        // Perpendicularity is enforced by `unit_axes_xy_from_planar_map` (returns None
        // for non-perpendicular axes), so the cross product yields a unit vector.
        "planar" => {
            let (ux, uy) = unit_axes_xy_from_planar_map(map)?;
            // Plane normal = ux × uy (3-component cross product).
            // Unit because ux ⊥ uy (perpendicularity guard enforced by the helper).
            let n = [
                ux[1] * uy[2] - ux[2] * uy[1],
                ux[2] * uy[0] - ux[0] * uy[2],
                ux[0] * uy[1] - ux[1] * uy[0],
            ];
            Some(vec![
                SpatialVector6::from_angular_linear([0.0, 0.0, 0.0], ux),
                SpatialVector6::from_angular_linear([0.0, 0.0, 0.0], uy),
                SpatialVector6::from_angular_linear(n, [0.0, 0.0, 0.0]),
            ])
        }
        // 2-DOF cylindrical joint: PRD §12 Q4 — columns are [translation, rotation]
        // matching JointValue::Cyl ordering.
        // Column 0 (translation/prismatic-equivalent): [0; unit_axis] — linear along axis.
        // Column 1 (rotation/revolute-equivalent): [unit_axis; 0] — angular about axis.
        "cylindrical" => {
            let [ax, ay, az] = unit_axis_from_map(map)?;
            Some(vec![
                SpatialVector6::from_angular_linear([0.0, 0.0, 0.0], [ax, ay, az]),
                SpatialVector6::from_angular_linear([ax, ay, az], [0.0, 0.0, 0.0]),
            ])
        }
        // 1-DOF revolute joint: PRD §5.1 — column = [unit_axis; 0].
        // Angular component is along the (unit-normalized) joint axis;
        // linear component is zero (revolute has no translational DOF).
        "revolute" => {
            let [ax, ay, az] = unit_axis_from_map(map)?;
            Some(vec![SpatialVector6::from_angular_linear(
                [ax, ay, az],
                [0.0, 0.0, 0.0],
            )])
        }
        // 1-DOF prismatic joint: PRD §5.1 — column = [0; unit_axis].
        // Linear component is along the (unit-normalized) joint axis;
        // angular component is zero (prismatic has no rotational DOF).
        "prismatic" => {
            let [ax, ay, az] = unit_axis_from_map(map)?;
            Some(vec![SpatialVector6::from_angular_linear(
                [0.0, 0.0, 0.0],
                [ax, ay, az],
            )])
        }
        // 0-DOF fixed joint: 6×0 motion-subspace (empty Vec).
        "fixed" => Some(Vec::new()),
        _ => None,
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

/// Scale a Jacobian Map's `angular` and `linear` components by `ratio`.
///
/// Returns `Value::Map` on success, `Value::Undef` if any component is
/// non-finite after scaling or the input shape is malformed.
fn scale_jacobian(jac: &Value, ratio: f64) -> Value {
    let m = match jac {
        Value::Map(m) => m,
        _ => return Value::Undef,
    };
    let read_vec3 = |key: &str| -> Option<[f64; 3]> {
        match m.get(&Value::String(key.to_string())) {
            Some(Value::Vector(items)) if items.len() == 3 => {
                let a = items[0].as_f64()?;
                let b = items[1].as_f64()?;
                let c = items[2].as_f64()?;
                Some([a, b, c])
            }
            _ => None,
        }
    };
    let ang = match read_vec3("angular") {
        Some(v) => v,
        None => return Value::Undef,
    };
    let lin = match read_vec3("linear") {
        Some(v) => v,
        None => return Value::Undef,
    };
    let scaled_ang = [ratio * ang[0], ratio * ang[1], ratio * ang[2]];
    let scaled_lin = [ratio * lin[0], ratio * lin[1], ratio * lin[2]];
    for v in scaled_ang.iter().chain(scaled_lin.iter()) {
        if !v.is_finite() {
            return Value::Undef;
        }
    }
    make_jacobian(scaled_ang, scaled_lin)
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

/// Extract `(dist, theta)` from a cylindrical motion-variable argument.
///
/// Accepts a 2-element `Value::List` whose elements are:
/// - `items[0]`: a length scalar (LENGTH-dim Scalar; a bare number is refused)
/// - `items[1]`: an angle scalar (ANGLE-dim Scalar, or bare Real/Int as radians)
///
/// Returns `None` if:
/// - the container is not a 2-element `List`,
/// - either element fails its dimension/finiteness contract
///   (`length_input` / `trig_input`, which also reject NaN/Inf and the
///   wrong-dimension Scalar).
///
/// The dim-swap case `[angle, length]` is rejected for free: `length_input`
/// rejects an angle Scalar (wrong dim) and `trig_input` rejects a length Scalar.
///
/// Container shape: List-only, mirroring the planar arm (joints.rs ~200).
/// Reify list literals `[a, b]` lower to `Value::List`, so accepting a
/// `Value::Vector` here would be reachable only from internal callers and
/// would create an asymmetry with planar that future readers would have to
/// re-derive. Keeping the surface narrow keeps the joint-zoo consistent.
fn cylindrical_motion_vars(value: &Value) -> Option<(f64, f64)> {
    let items = match value {
        Value::List(items) if items.len() == 2 => items,
        _ => return None,
    };
    let dist = length_input(&items[0]).ok().flatten()?;
    let theta = trig_input(&items[1])?;
    Some((dist, theta))
}

/// Extract the unit components of both `"axis_x"` and `"axis_y"` from a planar
/// joint Map.
///
/// Returns `Some((unit_x, unit_y))` on success, `None` if either field is
/// missing or not a Direction ([`axis_components`]), or the two axes are not
/// perpendicular (`|dot(unit_x, unit_y)| >= 1e-9`).
///
/// The perpendicularity predicate uses the same tolerance (1e-9) and formula as
/// the `"planar"` constructor arm of `eval_joints` (joints.rs:67-76), so any Map
/// the constructor accepts is also accepted here, and any Map this helper rejects
/// would have been rejected by the constructor.  The check is defence-in-depth:
/// the constructor rejects non-perpendicular axes before storing a Map, but
/// hand-built Maps can bypass the constructor and reach `transform_at` directly.
///
/// ## Why 1e-9?
///
/// `|dot(unit_x, unit_y)| < 1e-9` corresponds to axes within ~1e-9 rad
/// (~2e-4 arcsec) of true perpendicularity.  The threshold is deliberately
/// *tight* so that visibly non-perpendicular axes (e.g. dot ≈ 1e-6 ≈ 0.2 arcsec)
/// are rejected and surface as `Undef` rather than silently propagating as slop.
///
/// **Hand-typed unit vectors are unaffected.**  Exact unit vectors such as
/// `(1,0,0)` and `(0,1,0)` produce a literal `0.0` dot product in IEEE 754,
/// which trivially passes the 1e-9 guard.
///
/// **Typical FP-derived axes are also unaffected.**  Standard floating-point
/// chains (one or two normalisations, a rotation or two) accumulate roughly
/// 1e-15 error per operation — six orders of magnitude below the 1e-9 bound.
/// Only pathological chains (many successive rotations without re-normalisation)
/// can approach the bound; callers in that regime should pre-normalise their axes
/// (e.g. compute `axis_y = cross(axis_z, axis_x)` and re-normalise) rather than
/// relying on the constructor or this helper to absorb accumulated slop.
///
/// **Why not tune this threshold here?**  Per-purpose tolerances are explicitly
/// deferred to v0.2 — see `docs/prds/v0_2/per-purpose-tolerance.md` ("Status:
/// deferred to v0.2 per 2026-04-26 decision").  v0.1 carries a single global
/// tolerance with no per-purpose dispatch; hard-coded thresholds in joint
/// constructors will be revisited holistically when that infrastructure ships.
fn unit_axes_xy_from_planar_map(map: &BTreeMap<Value, Value>) -> Option<([f64; 3], [f64; 3])> {
    let axis_x_val = map.get(&Value::String("axis_x".to_string()))?;
    let axis_y_val = map.get(&Value::String("axis_y".to_string()))?;
    let unit_x = axis_components(axis_x_val)?;
    let unit_y = axis_components(axis_y_val)?;
    // Perpendicularity guard — mirrors the constructor check at joints.rs:67-76.
    // Parallel or anti-parallel axes produce a zero cross product, which would
    // yield a degenerate (all-zero) rotation axis in the `transform_at` planar
    // arm; return None so the caller propagates Undef instead of silently
    // producing an identity rotation.
    let dot = unit_x[0] * unit_y[0] + unit_x[1] * unit_y[1] + unit_x[2] * unit_y[2];
    if dot.abs() >= 1e-9 {
        return None;
    }
    Some((unit_x, unit_y))
}

/// Look up the `"axis"` field in a joint map and return its unit `[x, y, z]`
/// components, or `None` if the field is absent or not a Direction.
fn unit_axis_from_map(map: &BTreeMap<Value, Value>) -> Option<[f64; 3]> {
    axis_components(map.get(&Value::String("axis".to_string()))?)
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
/// Validates `comps` as a 3-element slice of finite LENGTH [`Value::Scalar`]s and
/// returns their SI values in metres.  Returns `None` on any mismatch.
///
/// Shared by the `Point`/`Vector` arm and the `Frame` arm of [`pivot_to_origin`]
/// so the LENGTH-and-finiteness discipline is defined in one place and both arms
/// stay in lock-step.
fn read_length3(comps: &[Value]) -> Option<[f64; 3]> {
    if comps.len() != 3 {
        return None;
    }
    let mut vals = [0.0f64; 3];
    for (i, comp) in comps.iter().enumerate() {
        match comp {
            Value::Scalar { si_value, dimension }
                if *dimension == DimensionVector::LENGTH =>
            {
                if !si_value.is_finite() {
                    return None;
                }
                vals[i] = *si_value;
            }
            _ => return None,
        }
    }
    Some(vals)
}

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

/// Build a quaternion `Value::Orientation` from a **pre-normalized** unit axis
/// `(nax, nay, naz)` and a rotation angle `theta` in radians.
///
/// Delegates to [`normalize_quaternion`] for a final unit-norm check to absorb
/// floating-point drift from the sin/cos computation.  Returns `Value::Undef`
/// only if inputs are non-finite or the computed norm underflows — both
/// unreachable in practice for finite, unit-magnitude axis inputs.
///
/// This mirrors the axis-angle path in `orientation::eval_orientation`
/// (`orient_axis_angle`).  A future scope expansion to `orientation.rs` can
/// lift this to `orientation::axis_angle_quaternion` and share it from both
/// call sites, eliminating the remaining duplication.
fn axis_angle_quaternion(nax: f64, nay: f64, naz: f64, theta: f64) -> Value {
    let half = theta / 2.0;
    let c = half.cos();
    let s = half.sin();
    normalize_quaternion(c, s * nax, s * nay, s * naz).unwrap_or(Value::Undef)
}

/// Evaluate `transform_at` for a simple (prismatic or revolute) joint map.
///
/// Dispatches on the pre-validated `kind` string (`"prismatic"` or `"revolute"`).
/// The caller is responsible for validating that `kind` is one of these two values;
/// passing a pre-validated `kind` keeps joint-kind validation in exactly one place
/// (the caller's match / guard) so a future new simple-joint kind only needs to be
/// added to the caller and this match — not to both separately.
/// Returns `Value::Undef` as a defence-in-depth fallback for any unrecognised kind,
/// and for any missing axis or invalid value argument.
fn transform_at_simple_joint(kind: &str, map: &BTreeMap<Value, Value>, value: &Value) -> Value {
    match kind {
        "prismatic" => {
            let [nax, nay, naz] = match unit_axis_from_map(map) {
                Some(a) => a,
                None => return Value::Undef,
            };
            // Accept Length Scalar or bare Real/Int as metres
            let dist = match length_input(value) {
                Ok(Some(d)) => d,
                Ok(None) | Err(_) => return Value::Undef,
            };
            // length_input already enforces finiteness for the Scalar/Real
            // branches; the Int branch yields finite f64 by construction.
            // This guard is defense-in-depth against future changes to
            // length_input.
            if !dist.is_finite() {
                return Value::Undef;
            }
            let translation = Value::Vector(vec![
                Value::length(dist * nax),
                Value::length(dist * nay),
                Value::length(dist * naz),
            ]);
            let rotation = Value::Orientation {
                w: 1.0,
                x: 0.0,
                y: 0.0,
                z: 0.0,
            };
            Value::Transform {
                rotation: Box::new(rotation),
                translation: Box::new(translation),
            }
        }
        "revolute" => {
            let [nax, nay, naz] = match unit_axis_from_map(map) {
                Some(a) => a,
                None => return Value::Undef,
            };
            // Accept Angle Scalar or bare Real/Int as radians
            let theta = match trig_input(value) {
                Some(t) => t,
                None => return Value::Undef,
            };
            // trig_input already enforces finiteness for the Scalar/Real
            // branches; the Int branch yields finite f64 by construction.
            // This guard is defense-in-depth against future changes to
            // trig_input (parallel to the same guard in the prismatic arm).
            if !theta.is_finite() {
                return Value::Undef;
            }
            let rotation = axis_angle_quaternion(nax, nay, naz, theta);
            let translation = Value::Vector(vec![
                Value::length(0.0),
                Value::length(0.0),
                Value::length(0.0),
            ]);
            Value::Transform {
                rotation: Box::new(rotation),
                translation: Box::new(translation),
            }
        }
        _ => Value::Undef,
    }
}

#[cfg(test)]
mod tests;
