//! Loop-closure machinery: value-level helpers operating on joint-Map `Value`s.
//!
//! This module provides the building blocks the kinematic snapshot evaluator
//! (future task 2585) and the generic Newton solver in
//! `crate::loop_closure_solver` use to drive closed-chain mechanisms to
//! consistency.  It is the value-side companion to `crate::loop_closure_solver`.
//!
//! ## γ widening (PRD KCC-γ, 2026-05-27)
//!
//! The per-joint motion-variable type widened from `f64` to
//! [`JointValue`](crate::loop_closure_value::JointValue), enabling planar
//! (3-DOF), spherical (3-DOF), and cylindrical (2-DOF) joints to participate
//! in closed-chain Newton solves.  Signatures of [`chain_transform`],
//! [`loop_residual_twist`], [`value_for_joint`], [`joint_range_midpoint`],
//! [`chain_jacobian_fd`], and [`extract_loop_closure_chains`] all changed
//! shape; callers no longer bridge through `&flatten_dofs(&vals)`.  The
//! Newton-state flat `Vec<f64>` boundary now lives entirely inside
//! `solve_loop_closure` (see `loop_closure_solver.rs`).
//!
//! Public API surface:
//!   * [`chain_transform`] — left-fold a sequence of joint Maps + motion
//!     variables into a single composed `Value::Transform`.
//!   * [`loop_residual_twist`] — log of `inv(T_a) · T_b`, returned as a
//!     6-vector twist suitable for stacking into a Newton residual.
//!   * [`joint_range_midpoint`] — joint-range midpoint for fresh-snapshot
//!     start strategy; recurses through `coupling` joints to the parent.
//!   * [`chain_jacobian_fd`] — central-difference chain Jacobian, one
//!     `[f64; 6]` column per free joint index.
//!
//! Twist convention: `[ω_x, ω_y, ω_z, v_x, v_y, v_z]` (angular first, linear last)
//! mirroring the `Map { angular, linear }` shape emitted by `transform_log` and
//! `joint_jacobian`.  All `[f64; 6]` returns and arguments in this module follow
//! this single canonical ordering.
//!
//! Jacobian strategy (v0.2 task 2 MVP): chain Jacobians use central-difference
//! finite difference ([`chain_jacobian_fd`]).  This is correct for all joint
//! kinds that [`value_for_joint`] handles (currently prismatic, revolute,
//! coupling, fixed); planar, spherical, and cylindrical are deferred to PRD
//! v0.2 kinematic task 2 (taskmaster #2670 — "FD fallback for multi-DOF
//! kinds") because their f64-per-joint scalar representation is insufficient.
//!
//! See `docs/prds/v0_2/kinematic-constraints.md` §"Loop-closure solver" for the
//! design rationale and convergence-tolerance defaults (1 µm position, 1 µrad
//! rotation — surfaced as `NewtonConfig` knobs in `crate::loop_closure_solver`).

use reify_core::Diagnostic;
use reify_ir::JointKind;
use reify_ir::Value;
use reify_ir::arg_acceptance::{
    ArgRejection, angle_spec, length_spec, read_arg, read_arg_or_bare,
};

use crate::eval_builtin;
use crate::loop_closure_value::JointValue;

/// Fold a chain of joint Maps into a single composed Transform.
///
/// `chain[i]` is a joint `Value::Map` (any kind in `joints::JOINT_KINDS`);
/// `values[i]` is its per-DOF motion variable carried as a typed
/// [`JointValue`]: `Scalar(v)` for single-DOF kinds (prismatic / revolute /
/// coupling / fixed — fixed's value is ignored), `Planar([x,y,θ])` /
/// `Sphere([w,x,y,z])` / `Cyl([d,θ])` for the three multi-DOF kinds.
///
/// Composition is left-to-right: `T_total = T_0 * T_1 * ... * T_{n-1}`,
/// matching the semantics of nesting joints from base outward.  Returns
/// `None` if any joint produces `Value::Undef` from `transform_at` (invalid
/// joint Map, dimension mismatch, JointValue variant mismatched to the
/// joint kind, etc.) or if `chain.len() != values.len()`.
///
/// KCC-γ (PRD §5.2) widened the per-joint type from `f64` to `JointValue` so
/// the multi-DOF kinds participate in chain composition.  Single-DOF chains
/// remain a strict subset: a `Vec<JointValue::Scalar(_)>` walks the same
/// dispatch path the pre-widening `&[f64]` signature did.
pub fn chain_transform(chain: &[Value], values: &[JointValue]) -> Option<Value> {
    if chain.len() != values.len() {
        return None;
    }
    let mut acc = eval_builtin("transform3_identity", &[]);
    if acc.is_undef() {
        return None;
    }
    for (joint, v) in chain.iter().zip(values.iter()) {
        let v_value = value_for_joint(joint, v)?;
        // PRD §7.2 no-bypass invariant (route 1): per-joint transforms MUST route through
        // `transform_at` and MUST NOT be reconstructed from the joint Map directly.
        // `transform_at` applies the "origin" pre-compose uniformly, so any offset is baked
        // in here. Verified behaviourally by
        // `chain_transform_offset_single_joint_equals_transform_at_route1`.
        let next = eval_builtin("transform_at", &[joint.clone(), v_value]);
        if next.is_undef() {
            return None;
        }
        let composed = eval_builtin("transform_compose", &[acc, next]);
        if composed.is_undef() {
            return None;
        }
        acc = composed;
    }
    Some(acc)
}

/// Compute the SE(3) loop-closure residual twist between two chains.
///
/// Returns `transform_log(transform_inverse(T_a) ⋅ T_b)` flattened to a
/// 6-element `[f64; 6]` in `[ω_x, ω_y, ω_z, v_x, v_y, v_z]` ordering.
///
/// Returns `None` if either chain produces a `None` from `chain_transform`,
/// or if any underlying SE(3) operation produces `Value::Undef`.
///
/// KCC-γ (PRD §5.2): both `vals_a` / `vals_b` are typed `&[JointValue]`
/// slices — the chain composition routes multi-DOF kinds through
/// `chain_transform` without re-flattening to a scalar vector.
pub fn loop_residual_twist(
    chain_a: &[Value],
    vals_a: &[JointValue],
    chain_b: &[Value],
    vals_b: &[JointValue],
) -> Option<[f64; 6]> {
    let t_a = chain_transform(chain_a, vals_a)?;
    let t_b = chain_transform(chain_b, vals_b)?;
    let t_a_inv = eval_builtin("transform_inverse", &[t_a]);
    if t_a_inv.is_undef() {
        return None;
    }
    let t_rel = eval_builtin("transform_compose", &[t_a_inv, t_b]);
    if t_rel.is_undef() {
        return None;
    }
    let twist_map = eval_builtin("transform_log", &[t_rel]);
    if twist_map.is_undef() {
        return None;
    }
    twist_map_to_array(&twist_map)
}

/// Convert a twist `Value::Map { angular, linear }` into the canonical
/// `[ω_x, ω_y, ω_z, v_x, v_y, v_z]` `[f64; 6]` layout.
///
/// Reads each Vector3 component via `Value::as_f64` (accepts `Real`, `Int`,
/// `Scalar`).  Returns `None` if either field is missing, malformed, or any
/// component is non-numeric.
fn twist_map_to_array(twist_map: &Value) -> Option<[f64; 6]> {
    let map = match twist_map {
        Value::Map(m) => m,
        _ => return None,
    };
    let read_vec3 = |key: &str| -> Option<[f64; 3]> {
        match map.get(&Value::String(key.to_string())) {
            Some(Value::Vector(items)) if items.len() == 3 => {
                let a = items[0].as_f64()?;
                let b = items[1].as_f64()?;
                let c = items[2].as_f64()?;
                if !a.is_finite() || !b.is_finite() || !c.is_finite() {
                    return None;
                }
                Some([a, b, c])
            }
            _ => None,
        }
    };
    let ang = read_vec3("angular")?;
    let lin = read_vec3("linear")?;
    Some([ang[0], ang[1], ang[2], lin[0], lin[1], lin[2]])
}

/// Return the midpoint of a joint's free-variable range, wrapped as a
/// `JointValue` whose variant matches the joint's kind:
///   * `prismatic` / `revolute` / `coupling` → `JointValue::Scalar(mid)`
///     where `mid` is the range midpoint in SI units (metres or radians).
///   * `planar` → `JointValue::Planar([mid_x, mid_y, mid_θ])` from the
///     three per-DOF range midpoints (`range_x`, `range_y`, `range_theta`).
///   * `spherical` → `JointValue::Sphere([1, 0, 0, 0])` — the identity
///     quaternion (axis-isotropic; the `range_angle` bound constrains
///     downstream solver motion magnitude, not the seed direction).
///   * `cylindrical` → `JointValue::Cyl([mid_d, mid_θ])` from
///     `translation_range` / `rotation_range` midpoints.
///
/// Returns `None` for joints whose range is missing, unbounded on either
/// side, for fixed (0-DOF) joints whose free-variable space is empty, or
/// for non-Map / unknown-kind inputs.
///
/// **Coupling note**: returns the *parent's* range midpoint (not scaled by
/// `ratio`), wrapped as `JointValue::Scalar`.  The free-variable space of a
/// coupling joint is the parent's motion variable — the coupling's
/// `transform_at` arm applies the ratio downstream when computing the
/// parent's coupled position.
///
/// KCC-γ (PRD §5.2) widened this from `Option<f64>` to `Option<JointValue>`
/// so multi-DOF kinds (planar, spherical, cylindrical) participate in the
/// chain machinery and the loop-closure Newton solver.  The kind is read
/// through [`joint_kind`] and dispatched on the typed [`JointKind`], so an
/// added kind is a compile error here rather than a silent `None`.
pub fn joint_range_midpoint(joint: &Value) -> Option<JointValue> {
    let map = match joint {
        Value::Map(m) => m,
        _ => return None,
    };
    match joint_kind(joint)? {
        JointKind::Prismatic | JointKind::Revolute => {
            let mid = range_midpoint(map, "range")?;
            Some(JointValue::Scalar(mid))
        }
        JointKind::Coupling => joint_range_midpoint(coupling_parent(joint)?),
        // 0-DOF — empty free-variable space; no midpoint to seed.
        JointKind::Fixed => None,
        JointKind::Planar => {
            let mid_x = range_midpoint(map, "range_x")?;
            let mid_y = range_midpoint(map, "range_y")?;
            let mid_theta = range_midpoint(map, "range_theta")?;
            Some(JointValue::Planar([mid_x, mid_y, mid_theta]))
        }
        // Axis-isotropic: identity quaternion is the canonical seed regardless
        // of `range_angle` (which bounds the rotation magnitude downstream).
        JointKind::Spherical => Some(JointValue::Sphere([1.0, 0.0, 0.0, 0.0])),
        JointKind::Cylindrical => {
            let mid_d = range_midpoint(map, "translation_range")?;
            let mid_theta = range_midpoint(map, "rotation_range")?;
            Some(JointValue::Cyl([mid_d, mid_theta]))
        }
    }
}

/// Lookup helper: extract the midpoint of a `Value::Range` stored at `key`
/// in a joint Map.  Returns `None` for missing keys, unbounded ranges, or
/// non-numeric / non-finite bounds.  Shared by `joint_range_midpoint`'s
/// per-kind arms (single-DOF `range`, planar `range_{x,y,theta}`,
/// cylindrical `translation_range` / `rotation_range`).
fn range_midpoint(
    map: &std::collections::BTreeMap<Value, Value>,
    key: &str,
) -> Option<f64> {
    let range = map.get(&Value::String(key.to_string()))?;
    let (lo, up) = match range {
        Value::Range {
            lower: Some(lo),
            upper: Some(up),
            ..
        } => (lo.as_ref(), up.as_ref()),
        _ => return None,
    };
    let lo_si = lo.as_f64()?;
    let up_si = up.as_f64()?;
    if !lo_si.is_finite() || !up_si.is_finite() {
        return None;
    }
    Some((lo_si + up_si) / 2.0)
}

/// Compute the chain Jacobian by finite difference: one twist column per
/// per-DOF storage component of every free joint.
///
/// For each `i ∈ free_indices`, the joint at `values[i]` contributes
/// `JointValue::as_f64_slice().len()` columns (1 for Scalar, 2 for Cyl, 3 for
/// Planar, 4 for Sphere — equal to `JointKind::storage_width()`).  Each column
/// perturbs one storage f64 by `±eps`, evaluates `chain_transform` at both
/// perturbed values, and computes
/// `transform_log(transform_inverse(T_minus) ⋅ T_plus) / (2*eps)` to recover
/// the central-difference column.  This is symmetric-error O(ε²) and works
/// for every joint kind `value_for_joint` handles (all seven JOINT_KINDS post
/// KCC-γ widening).  Each column is the derivative w.r.t. free joint `i`'s
/// motion variable, so every coupling of `chain[i]` in the chain moves with it
/// (`propagate_to_couplings`).
///
/// Returns `None` if `eps <= 0`, any free index is out of range, the
/// `chain.len() != values.len()`, or any `chain_transform` along the way
/// produces `None`.
///
/// Sphere slots contribute 4 raw-storage columns (matching `storage_width = 4`).
/// This is the shipped, PRD-ratified contract (§5.3) — no switch to 3
/// body-frame angular tangent columns is pending.  The redundant fourth
/// column reflects the off-manifold direction in unit-quaternion storage;
/// the solver damps it with per-component Tikhonov regularization
/// (`NewtonConfig::regularization_per_diag`, applied to the `JᵀJ` diagonal
/// in `solve_normal_equations`) and projects each iterate back to S³ via
/// the closure-internal `renormalize_quaternion` (see
/// `loop_closure_solver.rs`).
pub fn chain_jacobian_fd(
    chain: &[Value],
    values: &[JointValue],
    free_indices: &[usize],
    eps: f64,
) -> Option<Vec<[f64; 6]>> {
    if eps <= 0.0 || !eps.is_finite() {
        return None;
    }
    if chain.len() != values.len() {
        return None;
    }
    let n = chain.len();
    let mut cols: Vec<[f64; 6]> = Vec::new();
    for &i in free_indices {
        if i >= n {
            return None;
        }
        let width = values[i].as_f64_slice().len();
        for c in 0..width {
            let mut plus = values.to_vec();
            let mut minus = values.to_vec();
            perturb_storage_component(&mut plus[i], c, eps);
            perturb_storage_component(&mut minus[i], c, -eps);
            propagate_to_couplings(chain, &mut plus, i);
            propagate_to_couplings(chain, &mut minus, i);
            let t_plus = chain_transform(chain, &plus)?;
            let t_minus = chain_transform(chain, &minus)?;
            let t_minus_inv = eval_builtin("transform_inverse", &[t_minus]);
            if t_minus_inv.is_undef() {
                return None;
            }
            let rel = eval_builtin("transform_compose", &[t_minus_inv, t_plus]);
            if rel.is_undef() {
                return None;
            }
            let twist_map = eval_builtin("transform_log", &[rel]);
            if twist_map.is_undef() {
                return None;
            }
            let twist = twist_map_to_array(&twist_map)?;
            let scale = 1.0 / (2.0 * eps);
            let mut col = [0.0; 6];
            for k in 0..6 {
                col[k] = twist[k] * scale;
            }
            cols.push(col);
        }
    }
    Some(cols)
}

/// Add `delta` to the `c`-th storage f64 of a `JointValue` in place.
///
/// Used by [`chain_jacobian_fd`] to drive per-component central-difference
/// perturbations.  Out-of-range `c` is a no-op (defence-in-depth — the caller
/// derives `c` from `as_f64_slice().len()`, so this branch is unreachable
/// from normal use).
fn perturb_storage_component(jv: &mut JointValue, c: usize, delta: f64) {
    match jv {
        JointValue::Scalar(s) => {
            if c == 0 {
                *s += delta;
            }
        }
        JointValue::Cyl(arr) => {
            if c < 2 {
                arr[c] += delta;
            }
        }
        JointValue::Planar(arr) => {
            if c < 3 {
                arr[c] += delta;
            }
        }
        JointValue::Sphere(arr) => {
            if c < 4 {
                arr[c] += delta;
            }
        }
    }
}

/// Wrap a typed [`JointValue`] motion variable in the dimensioned `Value`
/// shape `transform_at` consumes per joint kind:
///
///   * `prismatic`   ← `Scalar(s)`           → `Value::length(s)` (metres)
///   * `revolute`    ← `Scalar(s)`           → `Value::angle(s)`  (radians)
///   * `coupling`    ← `Scalar(s)`           → length/angle per parent kind
///   * `fixed`       ← any                   → `Value::Real(0.0)` (ignored)
///   * `planar`      ← `Planar([x,y,θ])`     → `Value::List([length(x), length(y), angle(θ)])`
///   * `spherical`   ← `Sphere([w,x,y,z])`   → `Value::Orientation { w, x, y, z }`
///   * `cylindrical` ← `Cyl([d,θ])`          → `Value::List([length(d), angle(θ)])`
///
/// Returns `None` for unknown kinds, malformed Maps, or when the
/// `JointValue` variant does not match the joint kind (e.g. a `Planar`
/// JointValue paired with a revolute joint — the chain machinery
/// short-circuits to `None` so the caller's `transform_at` invocation never
/// receives a mismatched motion variable).
///
/// KCC-γ (PRD §5.2): widened from `(joint, f64) -> Option<Value>` to
/// `(joint, &JointValue) -> Option<Value>` to dispatch on the per-DOF
/// surface shape rather than a single f64.  The multi-DOF arms now produce
/// the exact `Value::List` / `Value::Orientation` shapes `transform_at`
/// accepts (joints.rs:239-393); chain_transform can fold any JOINT_KINDS
/// member without a parallel dispatch path.  The explicit per-arm match
/// (rather than relying on a catch-all `_ => None`) is retained so a future
/// kind addition cannot silently drift; the JOINT_KINDS-iteration partition
/// test in this module's `tests` block loud-fails any unhandled kind.
pub(crate) fn value_for_joint(joint: &Value, jv: &JointValue) -> Option<Value> {
    let map = match joint {
        Value::Map(m) => m,
        _ => return None,
    };
    let kind = match map.get(&Value::String("kind".to_string())) {
        Some(Value::String(s)) => s.as_str(),
        _ => return None,
    };
    match (kind, jv) {
        ("prismatic", JointValue::Scalar(s)) => Some(Value::length(*s)),
        ("revolute", JointValue::Scalar(s)) => Some(Value::angle(*s)),
        ("coupling", JointValue::Scalar(s)) => {
            let parent_map = match map.get(&Value::String("parent".to_string())) {
                Some(Value::Map(pm)) => pm,
                _ => return None,
            };
            let parent_kind = match parent_map.get(&Value::String("kind".to_string())) {
                Some(Value::String(s)) => s.as_str(),
                _ => return None,
            };
            match parent_kind {
                "prismatic" => Some(Value::length(*s)),
                "revolute" => Some(Value::angle(*s)),
                _ => None,
            }
        }
        // 0-DOF — JointValue ignored; sentinel `Real(0.0)` passes
        // `transform_at("fixed", _)`'s numeric guard.
        ("fixed", _) => Some(Value::Real(0.0)),
        ("planar", JointValue::Planar([x, y, theta])) => Some(Value::List(vec![
            Value::length(*x),
            Value::length(*y),
            Value::angle(*theta),
        ])),
        ("spherical", JointValue::Sphere([w, x, y, z])) => Some(Value::Orientation {
            w: *w,
            x: *x,
            y: *y,
            z: *z,
        }),
        ("cylindrical", JointValue::Cyl([d, theta])) => Some(Value::List(vec![
            Value::length(*d),
            Value::angle(*theta),
        ])),
        // Mismatched JointValue variant / joint kind (e.g. Planar paired
        // with a revolute joint) — surface as None so the chain
        // machinery short-circuits gracefully.
        _ => None,
    }
}

/// Solver-input bundle returned by [`extract_loop_closure_chains`].
///
/// Tuple layout — see the function's doc comment for the full per-field
/// contract (kept there to keep the field semantics next to the extraction
/// logic that produces them):
///
///   `(chain_a, vals_a, chain_b, vals_b_initial, free_b)`
///
/// Aliased here purely to satisfy `clippy::type_complexity` — the 5-tuple
/// is a one-shot return shape consumed by snapshot.rs's loop-closure arm
/// and not a durable structural concern, so a tuple alias (rather than a
/// new struct) keeps the call-site destructuring pattern unchanged.
///
/// KCC-γ step-10 (PRD §5.2): `vals_a` and `vals_b_initial` widen from
/// `Vec<f64>` to `Vec<JointValue>` so multi-DOF joints (planar / spherical /
/// cylindrical) flow into the Newton solver as typed per-DOF surfaces
/// (`JointValue::Planar([x,y,θ])`, `JointValue::Sphere([w,x,y,z])`,
/// `JointValue::Cyl([d,θ])`) rather than collapsing to None at the f64-shim.
pub type LoopClosureSolverInputs = (
    Vec<Value>,
    Vec<JointValue>,
    Vec<Value>,
    Vec<JointValue>,
    Vec<usize>,
);

/// Extract the per-loop solver inputs from a single `loop_closure` Map record.
///
/// Translates a `loop_closure` Map record (the kind appended to a Mechanism
/// Map's `loop_closures` list by the v0.2 builder) plus the user's
/// `bindings: &[Value]` slice into the five vectors the closed-chain Newton
/// solver in `crate::loop_closure_solver::solve_loop_closure_with_diagnostics`
/// consumes:
///
///   * `chain_a`         — the joints in `path_a` with the leading world
///     sentinel stripped (left-to-right composition order).
///   * `vals_a`          — the SI-unit motion values for `chain_a`,
///     resolved from `bindings` per-joint (prismatic → metres,
///     revolute → radians, coupling → parent's input units, fixed → `0.0`
///     sentinel since `transform_at` ignores the value).  Missing bindings
///     fall back to the joint's range midpoint.
///   * `chain_b`         — the joints in `path_b` with the world sentinel
///     stripped.
///   * `vals_b_initial`  — initial-guess SI values for `chain_b`. Joints with
///     a direct binding entry use the bound value; otherwise they resolve
///     through the same `resolve_joint_value` ladder as `chain_a`
///     (coupling → its parent's value, `fixed` → `0.0` sentinel, else range
///     midpoint).
///   * `free_b`          — positions in `chain_b` with no direct binding
///     whose joint is a driving joint (`joints::is_driving_joint`): `fixed`
///     and `coupling` contribute no free variable.  The solver iterates
///     these.
///
/// Returns `None` on:
///   * non-Map record,
///   * missing/non-List `path_a` or `path_b`,
///   * either path empty or missing the leading world sentinel,
///   * any chain joint that has no resolvable SI value (no binding, not
///     0-DOF, no midpoint — e.g. malformed Maps, unbounded ranges),
///   * any chain joint whose binding is present but refused (a value of the
///     wrong dimension or shape for its kind) — the author's bind is never
///     silently replaced by the range midpoint; [`binding_rejections`] names
///     the dimension refusals.
///
/// The world sentinel at chain head is identified by `kind = "world"`
/// (matching `mechanism::is_world`) and dropped before composition — the
/// closing-chain composition starts at the joint immediately attached to
/// world, not at the world sentinel itself.
///
/// **Pure value-side helper** — performs no FK walk and no solver invocation.
/// Built so it can be tested in isolation before snapshot.rs consumes it.
pub fn extract_loop_closure_chains(
    record: &Value,
    bindings: &[Value],
) -> Option<LoopClosureSolverInputs> {
    let map = match record {
        Value::Map(m) => m,
        _ => return None,
    };
    let path_a = match map.get(&Value::String("path_a".to_string())) {
        Some(Value::List(p)) => p.as_slice(),
        _ => return None,
    };
    let path_b = match map.get(&Value::String("path_b".to_string())) {
        Some(Value::List(p)) => p.as_slice(),
        _ => return None,
    };

    let chain_a = strip_world_sentinel(path_a)?;
    let chain_b = strip_world_sentinel(path_b)?;

    // chain_a is the spanning-tree (already-resolved) side: every joint must
    // resolve to a JointValue via direct binding, coupling-tracks-parent
    // recursion, fixed-joint sentinel, or range-midpoint fallback.  Any
    // joint that fails all four short-circuits the whole call to None.
    let mut vals_a = Vec::with_capacity(chain_a.len());
    for joint in &chain_a {
        let v_jv = resolve_joint_value(joint, bindings)?;
        vals_a.push(v_jv);
    }

    // chain_b is the closing side: a joint with a *direct* binding entry
    // is a fixed initial value; any joint without a direct binding is
    // resolved the same way chain_a's are, and becomes a free index unless
    // it is a 0-DOF link.
    //
    // **Symmetry note (task 7186).**  Both sides now resolve through the
    // SAME helper, `resolve_joint_value` — which layers direct binding,
    // coupling-tracks-parent recursion, the `fixed` 0-DOF sentinel, and the
    // range-midpoint fallback.  The two sides still differ in exactly one
    // respect, and it is the intended one: chain_b additionally records
    // which of its entries the solver may iterate.  A 0-DOF link in EITHER
    // path contributes its transform (`origin ∘ identity`) to the residual
    // without contributing a free variable, which is what lets
    // `mechanism::append_body` carry a closing call's `pose` into the
    // closure as a synthetic `{ kind: "fixed", origin: <pose> }` rigid link.
    //
    // That link occurs on chain_b ONLY.  `pose` on a closing call is the
    // transform of the rigid 0-DOF TIE `parent --pose--> at`, so the residual
    // is `T_tree(at) == T(parent) ∘ pose` — one pose, on the closing side.
    // `path_a` is joint-only (pinned by
    // `first_recorded_body_pose_stays_out_of_path_a` in mechanism.rs).  The
    // `EITHER` above is a property of this resolver, not a shape
    // `append_body` produces: it means a hand-built chain_a carrying such a
    // link would still resolve.
    //
    // Free-variable membership is `JointKind::is_driving`, so `fixed` and
    // `coupling` never get a free variable.  A coupling's slot carries its
    // parent's value; when that parent is free, the solver keeps chain_b's
    // coupled slots in step with it (`propagate_to_couplings`).  chain_a is
    // held fixed for the solve, so a chain_a coupling of a free chain_b joint
    // keeps its parent's seed: making both chains' unbound joints unknowns is
    // #8837 (R8).
    let mut vals_b_initial = Vec::with_capacity(chain_b.len());
    let mut free_b: Vec<usize> = Vec::new();
    for (i, joint) in chain_b.iter().enumerate() {
        if let Some(v_jv) = direct_binding_value(joint, bindings).ok()? {
            vals_b_initial.push(v_jv);
        } else {
            // KCC-γ step-10: multi-DOF kinds (planar / spherical /
            // cylindrical) produce per-DOF surfaces that flow directly into
            // the widened `Vec<JointValue>` solver-input shape.  The
            // f64-shim that collapsed multi-DOF midpoints to None is gone.
            //
            // `resolve_joint_value` re-checks the direct binding first; that
            // lookup is known to have missed here, so control always reaches
            // its coupling / fixed / midpoint arms.  A non-fixed joint with
            // no binding and no resolvable range still short-circuits the
            // whole call to None, exactly as the old `joint_range_midpoint?`
            // did.
            let jv = resolve_joint_value(joint, bindings)?;
            vals_b_initial.push(jv);
            // Free-variable membership is decided by the joint's declared
            // KIND, not by the resolved value: a genuinely free prismatic
            // whose range midpoint happens to be 0.0 must stay free, so
            // matching on `JointValue::Scalar(0.0)` would be wrong.
            if joint_kind(joint).is_some_and(JointKind::is_driving) {
                free_b.push(i);
            }
        }
    }

    Some((chain_a, vals_a, chain_b, vals_b_initial, free_b))
}

/// Read a joint Map's declared `kind` as the typed [`JointKind`].
///
/// SPOT for loop-closure kind DISCRIMINATION — [`joint_range_midpoint`],
/// [`resolve_joint_value`], free-variable membership and the solver's input
/// validation all dispatch through it, so the fixed/coupling split lives in one
/// place rather than in scattered `== "fixed"` literals, and an added kind is a
/// compile error in `joint_range_midpoint`'s typed match.
///
/// It is NOT the SPOT for the per-kind VALUE encodings ([`value_for_joint`],
/// [`jointvalue_from_bound_value`]): those match the kind string jointly with a
/// [`JointValue`] payload, so a kind rename touches them too.
///
/// Returns `None` for a non-Map, a missing or non-String `kind` field, or a
/// string [`JointKind::from_str`] does not recognise. All three collapse to the
/// same "no typed kind" answer because every caller here handles an
/// unrecognised joint exactly as it handles a recognised one it has no arm for.
pub(crate) fn joint_kind(joint: &Value) -> Option<JointKind> {
    match joint {
        Value::Map(m) => match m.get(&Value::String("kind".to_string())) {
            Some(Value::String(s)) => JointKind::from_str(s),
            _ => None,
        },
        _ => None,
    }
}

/// Strip the leading world sentinel from a path (`[world, j_1, ..., j_k]` →
/// `[j_1, ..., j_k]`).  Returns None if the path is shorter than 2 elements
/// (the stripped tail would terminate before the closing joint) or if the
/// first element is not a `kind = "world"` Map.
///
/// Mirrors `crate::loop_closure_solver::strip_world_sentinel` (same body). It
/// is not called from here because `loop_closure_solver` depends on this
/// module, so the call would close a module cycle
/// (`scripts/assert-module-scc.py`).
fn strip_world_sentinel(path: &[Value]) -> Option<Vec<Value>> {
    if path.len() < 2 {
        return None;
    }
    let first = path.first()?;
    let is_world = match first {
        Value::Map(m) => {
            m.get(&Value::String("kind".to_string())) == Some(&Value::String("world".to_string()))
        }
        _ => false,
    };
    if !is_world {
        return None;
    }
    Some(path[1..].to_vec())
}

/// A present binding whose value does not read as its joint's motion
/// variable: the wrong dimension (see [`BindRejection`]) or the wrong shape.
struct RefusedBinding;

/// Look up a joint's motion value via a *direct* binding entry (no coupling
/// recursion, no midpoint fallback), read per the joint's kind by
/// [`jointvalue_from_bound_value`].
///
/// `Ok(None)` when no binding entry's `joint` field is structurally equal to
/// `joint`; `Err` when one is but its `value` is refused — so a caller never
/// mistakes a refused bind for an unbound joint and seeds it from the range
/// midpoint instead.
///
/// Used in the closing-side `chain_b` walk to distinguish "user-pinned
/// joint with explicit binding" (fixed initial value) from "free joint
/// the solver should iterate" (no direct binding, falls through to
/// midpoint seed + free_b membership).
fn direct_binding_value(
    joint: &Value,
    bindings: &[Value],
) -> Result<Option<JointValue>, RefusedBinding> {
    let Some(bound) = bound_value(joint, bindings) else {
        return Ok(None);
    };
    match jointvalue_from_bound_value(joint, bound) {
        Ok(Some(jv)) => Ok(Some(jv)),
        Ok(None) | Err(_) => Err(RefusedBinding),
    }
}

/// The `value` of the first binding entry whose `joint` is structurally equal
/// to `joint` — the same left-to-right first match as snapshot.rs's
/// `value_for`. Malformed entries are skipped.
fn bound_value<'a>(joint: &Value, bindings: &'a [Value]) -> Option<&'a Value> {
    bindings.iter().find_map(|entry| match entry {
        Value::Map(map) if map.get(&Value::String("joint".to_string())) == Some(joint) => {
            map.get(&Value::String("value".to_string()))
        }
        _ => None,
    })
}

/// A bound value refused by dimension: the rejection, and for a multi-DOF
/// joint the index of the refused component.
struct BindRejection {
    component: Option<usize>,
    rejection: ArgRejection,
}

/// A LENGTH motion component in metres: a finite LENGTH Scalar. A bare number
/// is refused — it would otherwise read as metres, the 10-vs-10mm hazard.
pub(crate) fn length_component(v: &Value) -> Result<Option<f64>, ArgRejection> {
    Ok(read_arg(v, &length_spec())?.filter(|m| m.is_finite()))
}

/// An ANGLE motion component in radians: a finite ANGLE Scalar, or a bare
/// number read as radians (the legacy spelling `transform_at`'s `trig_input`
/// also accepts; retiring it is PRD 3's).
fn angle_component(v: &Value) -> Result<Option<f64>, ArgRejection> {
    Ok(read_arg_or_bare(v, &angle_spec())?.filter(|r| r.is_finite()))
}

/// Convert a bound `Value` (the `value` field of a `bind(joint, value)`
/// binding Map) into the typed `JointValue` shape that matches the joint's
/// kind, reading each component at its own dimension.  Inverse of
/// [`value_for_joint`] — `direct_binding_value` calls this after locating a
/// matching binding entry.
///
/// Per-kind surface contract (mirrors [`value_for_joint`]):
///   * `prismatic` ← LENGTH                  → `Scalar(m)`
///   * `revolute`  ← ANGLE (or bare radians) → `Scalar(rad)`
///   * `coupling`                            → recurses through `parent` kind
///   * `fixed`                               → `Scalar(0.0)` (value ignored)
///   * `planar`     ← `Value::List([len, len, ang])` → `Planar([x, y, θ])`
///   * `spherical`  ← `Value::Orientation`           → `Sphere([w, x, y, z])`
///   * `cylindrical` ← `Value::List([len, ang])`     → `Cyl([d, θ])`
///
/// `Err` names the component refused by dimension; `Ok(None)` is any other
/// unreadable value (wrong shape, unresolved, non-finite, unknown kind).
fn jointvalue_from_bound_value(
    joint: &Value,
    bound: &Value,
) -> Result<Option<JointValue>, BindRejection> {
    let map = match joint {
        Value::Map(m) => m,
        _ => return Ok(None),
    };
    let kind = match map.get(&Value::String("kind".to_string())) {
        Some(Value::String(s)) => s.as_str(),
        _ => return Ok(None),
    };
    let whole = |rejection| BindRejection {
        component: None,
        rejection,
    };
    let component = |reader: fn(&Value) -> Result<Option<f64>, ArgRejection>,
                     items: &[Value],
                     index: usize| {
        reader(&items[index]).map_err(|rejection| BindRejection {
            component: Some(index),
            rejection,
        })
    };
    match kind {
        "prismatic" => Ok(length_component(bound).map_err(whole)?.map(JointValue::Scalar)),
        "revolute" => Ok(angle_component(bound).map_err(whole)?.map(JointValue::Scalar)),
        "coupling" => match map.get(&Value::String("parent".to_string())) {
            Some(parent) => jointvalue_from_bound_value(parent, bound),
            None => Ok(None),
        },
        // 0-DOF: `transform_at("fixed", _)` ignores the value; downstream
        // chain machinery ignores the Scalar payload via the kind dispatch.
        "fixed" => Ok(Some(JointValue::Scalar(0.0))),
        "planar" => {
            let items = match bound {
                Value::List(items) if items.len() == 3 => items,
                _ => return Ok(None),
            };
            let x = component(length_component, items, 0)?;
            let y = component(length_component, items, 1)?;
            let theta = component(angle_component, items, 2)?;
            Ok(x.zip(y)
                .zip(theta)
                .map(|((x, y), theta)| JointValue::Planar([x, y, theta])))
        }
        "spherical" => match bound {
            Value::Orientation { w, x, y, z } => Ok(Some(JointValue::Sphere([*w, *x, *y, *z]))),
            _ => Ok(None),
        },
        "cylindrical" => {
            let items = match bound {
                Value::List(items) if items.len() == 2 => items,
                _ => return Ok(None),
            };
            let d = component(length_component, items, 0)?;
            let theta = component(angle_component, items, 1)?;
            Ok(d.zip(theta).map(|(d, theta)| JointValue::Cyl([d, theta])))
        }
        _ => Ok(None),
    }
}

/// The diagnostics `builtin` (`snapshot`) owes for `bindings`: one
/// `DimensionedArgRejected` Error per binding whose value its joint refuses
/// by dimension, named `bindings[i].value` (`bindings[i].value[c]` for a
/// multi-DOF component), worded by the shared reader.
pub(crate) fn binding_rejections(builtin: &str, bindings: &[Value]) -> Vec<Diagnostic> {
    bindings
        .iter()
        .enumerate()
        .filter_map(|(i, entry)| {
            let Value::Map(map) = entry else {
                return None;
            };
            let joint = map.get(&Value::String("joint".to_string()))?;
            let value = map.get(&Value::String("value".to_string()))?;
            let BindRejection {
                component,
                rejection,
            } = jointvalue_from_bound_value(joint, value).err()?;
            let path = match component {
                Some(c) => format!("bindings[{i}].value[{c}]"),
                None => format!("bindings[{i}].value"),
            };
            Some(rejection.to_error(builtin, &path))
        })
        .collect()
}

/// Resolve a joint's motion value to a typed [`JointValue`] via the same
/// fallback chain `snapshot::value_for` uses.
///
/// Resolution order:
/// 1. Direct binding by structural `Value::Eq` on the joint Map; a refused
///    binding resolves to None rather than falling through.
/// 2. Coupling-tracks-parent: when `joint` is a coupling and isn't directly
///    bound, recurse on the coupling's `parent` joint.
/// 3. Fixed joint sentinel: `JointValue::Scalar(0.0)` (snapshot.rs's
///    `transform_at` arm ignores the second argument for fixed joints).
/// 4. Range-midpoint fallback via [`joint_range_midpoint`] (per-kind
///    surface: Length / Planar / Sphere / Cyl).
///
/// Returns None for malformed joint Maps, unknown kinds, or joints with no
/// resolvable value (no binding AND no midpoint — e.g. a planar joint with
/// no range_x).  KCC-γ step-10: multi-DOF kinds now resolve to the typed
/// per-DOF surface rather than collapsing to None at the f64-shim.
fn resolve_joint_value(joint: &Value, bindings: &[Value]) -> Option<JointValue> {
    if let Some(v) = direct_binding_value(joint, bindings).ok()? {
        return Some(v);
    }
    if let Some(parent) = coupling_parent(joint) {
        return resolve_joint_value(parent, bindings);
    }
    if joint_kind(joint) == Some(JointKind::Fixed) {
        return Some(JointValue::Scalar(0.0));
    }
    joint_range_midpoint(joint)
}

/// The `parent` joint of a coupling; `None` for every other kind.
fn coupling_parent(joint: &Value) -> Option<&Value> {
    match (joint_kind(joint)?, joint) {
        (JointKind::Coupling, Value::Map(m)) => m.get(&Value::String("parent".to_string())),
        _ => None,
    }
}

/// A coupling has no motion variable of its own: its slot carries its parent's
/// (as in [`resolve_joint_value`] and snapshot's `value_for`), so when slot
/// `driver` moves, every slot of `chain` coupled to `chain[driver]` moves with
/// it (#7497).  Slots of any other chain are untouched.
pub(crate) fn propagate_to_couplings(chain: &[Value], values: &mut [JointValue], driver: usize) {
    let (Some(parent), Some(driven)) = (chain.get(driver), values.get(driver).cloned()) else {
        return;
    };
    for (joint, slot) in chain.iter().zip(values.iter_mut()) {
        if coupling_parent(joint) == Some(parent) {
            *slot = driven.clone();
        }
    }
}

/// Whether `joint`'s slot moves with `target`'s motion variable: it is `target`
/// itself, or a coupling of it, whose slot carries its parent's value.
fn moves_with(joint: &Value, target: &Value) -> bool {
    joint == target || coupling_parent(joint) == Some(target)
}

/// Default central-difference step for [`loop_residual_jacobian_by_joint`].
pub const DEFAULT_LOOP_JACOBIAN_FD_STEP: f64 = 1e-7;

/// Compute the loop-closure residual Jacobian with respect to caller-supplied
/// tree-joint targets by central-difference of the full two-chain residual.
///
/// # GAP 1 resolution
///
/// Unlike [`chain_jacobian_fd`], which differentiates a single chain w.r.t.
/// that chain's free joints, this function differentiates the full two-chain
/// residual `loop_residual_twist(chain_a, vals_a, chain_b, vals_b)` w.r.t.
/// each caller-supplied target joint.  For each target joint the perturbation
/// is applied **everywhere that joint appears in either chain** (located by
/// structural `Value::Eq`) so that a joint shared between chain_a and chain_b
/// (a world-rooted prefix joint) is perturbed consistently in both chains,
/// yielding the correct total derivative.  Every slot coupled to the target
/// is perturbed with it, in either chain, because a coupling's slot carries
/// its parent's value: as in [`chain_jacobian_fd`], a column is the derivative
/// w.r.t. the target's motion variable.
///
/// A target is expected to be a driving joint.  A coupling target is perturbed
/// as given, as though it were independent.  `closed_chain_inverse_dynamics`
/// never passes one: a coupling body has no motion subspace, so that solve is
/// undef before it gets here, and #8847 makes that a coded refusal.
///
/// The closing joint is **not** excluded from `target_joints`. In the
/// parent-conflict shape it IS a spanning-tree `at` joint — its
/// first-recorded edge is precisely what made the second edge a conflict —
/// so `closed_chain_inverse_dynamics` passes it like any other tree joint.
/// The in-tree witness is
/// `closed_chain_idyn_e2e.rs::closed_4bar_live_constraint_rank`, which lists
/// `j_coupler_tip` in its `target_joints` under the comment
/// "// also the closing joint".
///
/// Task 7186 changed **where** the closing joint is perturbed, not whether.
/// It now occurs exactly once, at the tail of `chain_a`, so its column is the
/// derivative through `chain_a` alone.  Before 7186 it was appended to
/// `chain_b` as well, and the perturb-every-occurrence rule above
/// differentiated both copies together.  Its column is a genuine constraint
/// column, and nothing downstream removes the closing joint's directions (see
/// [`reduce_constraint_rank`](crate::dynamics::closed_chain::reduce_constraint_rank)).
///
/// # Parameters
/// - `chain_a`, `vals_a`: spanning-tree side of the loop; `vals_a.len()` must
///   equal `chain_a.len()`.
/// - `chain_b`, `vals_b`: closing side; `vals_b.len()` must equal
///   `chain_b.len()`.
/// - `target_joints`: the ordered list of tree `at` joints to differentiate
///   w.r.t.  Each single-DOF joint contributes one `[f64; 6]` column;
///   multi-DOF joints contribute `JointValue::as_f64_slice().len()` columns.
///   A joint that **neither chain carries**, itself or through a coupling,
///   contributes a zero column (it has no perturbation site — the resulting
///   constraint Jacobian column is genuinely zero for that coordinate).
/// - `eps`: central-difference step size.  Must be positive and finite.
///
/// # Returns
/// `Some(columns)` — one `[f64; 6]` column per storage component per target
/// joint, in target order (single-DOF: one column; multi-DOF: flat).
///
/// Returns `None` on:
///   * `eps <= 0` or non-finite,
///   * `chain_a.len() != vals_a.len()` or `chain_b.len() != vals_b.len()`,
///   * any call to `loop_residual_twist` returns `None` (malformed chain,
///     unknown joint kind, or transform Undef).
pub fn loop_residual_jacobian_by_joint(
    chain_a: &[Value],
    vals_a: &[JointValue],
    chain_b: &[Value],
    vals_b: &[JointValue],
    target_joints: &[Value],
    eps: f64,
) -> Option<Vec<[f64; 6]>> {
    if eps <= 0.0 || !eps.is_finite() {
        return None;
    }
    if chain_a.len() != vals_a.len() || chain_b.len() != vals_b.len() {
        return None;
    }

    let mut columns: Vec<[f64; 6]> = Vec::new();

    for target in target_joints {
        // Determine the storage width for this target by scanning either chain
        // for a slot that moves with it.  If neither chain carries it, the
        // width defaults to 1 (scalar single-DOF fallback); the resulting
        // zero perturbation produces a zero column regardless.
        let width: usize = chain_a
            .iter()
            .zip(vals_a.iter())
            .find_map(|(j, v)| moves_with(j, target).then(|| v.as_f64_slice().len()))
            .or_else(|| {
                chain_b
                    .iter()
                    .zip(vals_b.iter())
                    .find_map(|(j, v)| moves_with(j, target).then(|| v.as_f64_slice().len()))
            })
            .unwrap_or(1);

        for c in 0..width {
            let mut va_plus = vals_a.to_vec();
            let mut va_minus = vals_a.to_vec();
            let mut vb_plus = vals_b.to_vec();
            let mut vb_minus = vals_b.to_vec();

            // Perturb every slot of chain_a that moves with `target`.
            for (i, j) in chain_a.iter().enumerate() {
                if moves_with(j, target) {
                    perturb_storage_component(&mut va_plus[i], c, eps);
                    perturb_storage_component(&mut va_minus[i], c, -eps);
                }
            }
            // Perturb every slot of chain_b that moves with `target`.
            for (i, j) in chain_b.iter().enumerate() {
                if moves_with(j, target) {
                    perturb_storage_component(&mut vb_plus[i], c, eps);
                    perturb_storage_component(&mut vb_minus[i], c, -eps);
                }
            }

            // PRD §7.2 no-bypass invariant (route 3): this central-difference
            // evaluates `loop_residual_twist`, which internally calls `chain_transform`
            // → `transform_at`. The offset is inherited automatically through that call
            // chain — this site MUST NOT reconstruct per-joint transforms directly.
            // Verified behaviourally by γ B8 route-3 test and the B5 Jacobian test.
            let rp = loop_residual_twist(chain_a, &va_plus, chain_b, &vb_plus)?;
            let rm = loop_residual_twist(chain_a, &va_minus, chain_b, &vb_minus)?;

            let scale = 1.0 / (2.0 * eps);
            let mut col = [0.0f64; 6];
            for k in 0..6 {
                col[k] = (rp[k] - rm[k]) * scale;
            }
            columns.push(col);
        }
    }

    Some(columns)
}

#[cfg(test)]
mod tests;
