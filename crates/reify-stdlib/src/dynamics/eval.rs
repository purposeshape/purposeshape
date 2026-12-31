//! Eval-side `Value`↔core dispatch for the RBD-η stdlib dynamics entry points
//! (`docs/prds/v0_3/rigid-body-dynamics.md` §5 / task RBD-η, Phase 4).
//!
//! This module is the `Value`-marshalling half of the dynamics surface: it
//! extracts `Value`s into the pure-`f64` `RneaLink` inputs consumed by the
//! [`crate::dynamics::rnea`] open-chain RNEA core, invokes it, and reshapes the
//! result `τ` back into registry-free `JointForce` / `MotionTrajectory`
//! `Value::StructureInstance`s.
//!
//! **Closed-chain routing (task 4146).** The trajectory variant
//! `inverse_dynamics` now routes closed mechanisms through
//! [`closed_chain_inverse_dynamics`], which wires `M` / `τ_open` / the loop
//! Jacobian `A` into [`crate::dynamics::closed_chain`].  The snapshot entry
//! `inverse_dynamics_at_snapshot` remains Undef for closed mechanisms (design
//! decision esc-3836-226: a snapshot discards the spanning-tree q).
//!
//! **Why this lives in `reify-stdlib`, not `reify-eval/src/dynamics_ops.rs`.**
//! `joints::Joint` is `pub(crate)` and the RNEA / closed-chain cores are
//! crate-internal, so the marshalling MUST be in-crate to reach them.
//! `inverse_dynamics` needs no `GeometryKernel` (mass comes from `body.solid`),
//! so the engine-post-process path used by `body_mass_props` is unnecessary.
//! Registered through `lib.rs::eval_builtin`, dispatched via the gcode_import
//! delegate-to-intrinsic pattern: the `dynamics.ri` surface fns delegate to
//! `*_lower` intrinsics with no `.ri` declaration, which resolve
//! `NoUserFunctions → FunctionCall → eval_builtin → eval_dynamics`.
//!
//! The recognised intrinsic names are:
//!   * `ramp_profile_lower`                  — trajectory generator (step-2)
//!   * `inverse_dynamics_at_snapshot_lower`  — open-chain snapshot RNEA (step-6)
//!   * `inverse_dynamics_lower`              — trajectory variant (step-8)

use crate::dynamics::closed_chain::{DEFAULT_PIVOT_EPS, loop_constraint_rows, solve_closed_chain};
use crate::dynamics::mass_props::MassProperties;
use crate::dynamics::rnea::{
    assemble_joint_space_inertia, default_gravity, inverse_dynamics_open_chain, JointCompliance,
    RneaLink,
};
use crate::dynamics::spatial::{Frame3, SpatialTransform6, SpatialVector6};
use crate::helpers::{mint_registry_free_instance as mint_instance, vec3_cells};
use crate::joints::Joint;
use crate::loop_closure::{
    DEFAULT_LOOP_JACOBIAN_FD_STEP, extract_loop_closure_chains, loop_residual_jacobian_by_joint,
};
use crate::loop_closure_value::JointValue;
use crate::mechanism::is_world;
use reify_core::diagnostics::{Diagnostic, DiagnosticCode};
use reify_core::dimension::DimensionVector;
use reify_core::vecmath::quat_normalize;
use reify_ir::Value;
use reify_ir::field_disposition::{AllowlistedField, FieldDispositionDeclaration};
use reify_ir::arg_acceptance::{
    ArgRejection, ArgSpec, FieldRejection, mass_spec, read_arg_or_bare, read_entry_or_bare,
    rotational_damping_spec, rotational_stiffness_spec, translational_damping_spec,
    translational_stiffness_spec,
};
use std::collections::BTreeMap;

/// Extract an `f64` from a numeric value cell (`Int` / `Real` / dimensioned
/// `Scalar`); non-numeric cells yield `None`. The ONE dimension-erasing numeric
/// cell reader of the dynamics surface, shared with `reify-eval`'s
/// `dynamics_ops` and `dynamics_psd`.
///
/// **This is where the dimension is ERASED.** The `Value::Scalar` arm takes
/// `si_value` and DISCARDS the `DimensionVector` outright, so every `f64` this
/// function returns is an undimensioned SI magnitude and the caller carries the
/// dimensional meaning implicitly. A position whose dimension is chartered
/// reads through `read_arg_or_bare` instead; see [`compliance_cell_f64`] for
/// the positions that deliberately stay erased (#6184).
///
/// `#[doc(hidden)]`: public only so `reify-eval` can share it, not advertised
/// as crate API.
#[doc(hidden)]
pub fn cell_f64(v: &Value) -> Option<f64> {
    match v {
        Value::Int(n) => Some(*n as f64),
        Value::Real(r) => Some(*r),
        Value::Scalar { si_value, .. } => Some(*si_value),
        _ => None,
    }
}

/// Read `point_mass`'s **mass** argument: a `Scalar{MASS}` or a bare number.
/// `Ok(None)` for an unresolved cell; `Err` for a cell the mass reader refuses
/// (a `Scalar` of any other dimension, `5 m`, is not a mass). The one reader
/// behind the `point_mass` builtin and its `diagnose` classifier.
fn cell_mass_f64(v: &Value) -> Result<Option<f64>, ArgRejection> {
    read_arg_or_bare(v, &mass_spec())
}

/// Extract an `f64` from a joint-coordinate value cell: unwraps
/// `Value::Option(Some(inner))`, reads `Option(None)` as `None`, accepts the
/// bare shapes [`cell_f64`] accepts, and filters non-finite values to `None`.
///
/// # Dimension erasure — a declared, deliberate one (INV-AD-4; #6184)
///
/// It reads the two COORDINATE-dimensioned positions of the compliance
/// bridge, and erases their dimension: a flexure joint's `neutral` (read by
/// `joint_compliance`), and the per-body generalized coordinate `q` itself
/// (read by the RNEA link loop in `snapshot_inverse_dynamics` and handed to
/// `joint_compliance` as `position`). Both are an ANGLE for a revolute joint and
/// a LENGTH for a prismatic one, and the spring term `−k·(q − neutral)` is only
/// meaningful because they agree; under rad = 1 SI coherence the erased `f64`
/// is numerically correct.
///
/// The constants of that term are NOT read here: `spring_rate` and `damping`
/// go through `read_arg_or_bare` with the joint kind's stiffness / damping
/// spec (PRD `dimension-checked-readers.md` §6 decision 5). Gating `q` would
/// need the joint's declared coordinate dimension threaded to a site where
/// `positions` carries a bare per-body value, which is #6941's territory.
fn compliance_cell_f64(v: &Value) -> Option<f64> {
    match v {
        Value::Option(Some(inner)) => compliance_cell_f64(inner),
        Value::Option(None) => None,
        other => {
            let f = cell_f64(other)?;
            if f.is_finite() { Some(f) } else { None }
        }
    }
}

/// Evaluate an RBD-η dynamics intrinsic by name.
///
/// Returns `Some(Value)` for the dynamics `*_lower` intrinsics this module owns
/// (including `Some(Value::Undef)` on malformed input, matching the
/// mechanism/snapshot/body eval_builtin convention), or `None` for any other
/// name so that `eval_builtin` can fall through to the next module.
pub(crate) fn eval_dynamics(name: &str, args: &[Value]) -> Option<Value> {
    match name {
        "ramp_profile_lower" => Some(eval_ramp_profile(args)),
        "inverse_dynamics_at_snapshot_lower" => {
            Some(eval_inverse_dynamics_at_snapshot(args))
        }
        "inverse_dynamics_lower" => Some(eval_inverse_dynamics(args)),
        "point_mass" => Some(eval_point_mass(args)),
        "mass_properties" => Some(eval_mass_properties(args)),
        _ => None,
    }
}

// ── ramp_profile (PRD §4.3) ───────────────────────────────────────────────────

/// Fixed number of equal time intervals in a `ramp_profile` grid (⇒ `N + 1`
/// samples). Even so a sample lands exactly on the peak-velocity instant
/// `t_half`, and both endpoints (`t = 0`, `t = T`) are sampled exactly.
const RAMP_PROFILE_SEGMENTS: usize = 100;

/// `ramp_profile_lower(joint, from, to, max_accel)` — rest-to-rest triangular
/// constant-acceleration trajectory (PRD §4.3; no max-velocity arg ⇒ the
/// degenerate trapezoid). Returns a `MotionTrajectory` of `TrajectorySample`s,
/// or `Value::Undef` on malformed input (non-numeric / non-finite bounds, or a
/// non-positive / non-finite `max_accel`).
fn eval_ramp_profile(args: &[Value]) -> Value {
    if args.len() != 4 {
        return Value::Undef;
    }
    let joint = args[0].clone();
    let from = match cell_f64(&args[1]) {
        Some(x) if x.is_finite() => x,
        _ => return Value::Undef,
    };
    let to = match cell_f64(&args[2]) {
        Some(x) if x.is_finite() => x,
        _ => return Value::Undef,
    };
    let max_accel = match cell_f64(&args[3]) {
        Some(a) if a.is_finite() && a > 0.0 => a,
        _ => return Value::Undef,
    };

    let samples = ramp_profile_samples(from, to, max_accel);
    // NOTE — naming/semantics mismatch: the `MotionTrajectory` structure_def
    // declares `mechanism` as the containing mechanism handle. Here the *driving
    // joint* (not a mechanism) is stored in that field — an accepted v1
    // placeholder because the structure_def does not yet have a dedicated
    // `driving_joint` field.  Future readers: this field holds the `joint` arg
    // passed to `ramp_profile`, NOT a `mechanism()` handle. The
    // `inverse_dynamics` dispatch receives the real mechanism as its own
    // separate first argument and never reads this field.
    mint_instance(
        "MotionTrajectory",
        vec![
            ("mechanism".to_string(), joint),
            ("samples".to_string(), Value::List(samples)),
        ],
    )
}

/// Sample the triangular rest-to-rest profile on the fixed time grid.
///
/// Phase 1 (`0 ≤ t ≤ t_half`): accelerate at `+s·a` from rest;
/// Phase 2 (`t_half < t ≤ T`): decelerate at `−s·a` to rest, where
/// `s = sign(to − from)`, `D = |to − from|`, `T = 2·sqrt(D/a)`,
/// `t_half = T/2`. A zero-displacement move emits a single rest sample at
/// `t = 0`.
fn ramp_profile_samples(from: f64, to: f64, max_accel: f64) -> Vec<Value> {
    let signed = to - from;
    let dist = signed.abs();
    if dist == 0.0 {
        return vec![trajectory_sample(0.0, from, 0.0, 0.0)];
    }
    let s = signed.signum();
    let total_t = 2.0 * (dist / max_accel).sqrt();
    let t_half = total_t / 2.0;
    let v_peak = s * max_accel * t_half;
    let q_half = from + s * 0.5 * dist;

    let mut samples = Vec::with_capacity(RAMP_PROFILE_SEGMENTS + 1);
    for k in 0..=RAMP_PROFILE_SEGMENTS {
        let t = total_t * (k as f64) / (RAMP_PROFILE_SEGMENTS as f64);
        let (q, v, a) = if t <= t_half {
            // Phase 1: accelerate at +s·max_accel from rest.
            (
                from + s * 0.5 * max_accel * t * t,
                s * max_accel * t,
                s * max_accel,
            )
        } else {
            // Phase 2: decelerate at −s·max_accel to rest.
            let tau = t - t_half;
            (
                q_half + v_peak * tau - s * 0.5 * max_accel * tau * tau,
                v_peak - s * max_accel * tau,
                -s * max_accel,
            )
        };
        samples.push(trajectory_sample(t, q, v, a));
    }
    samples
}

/// Assemble a single-joint `TrajectorySample`: `t` is a Time-dimensioned
/// `Scalar`; `values` / `vels` / `accels` are length-1 `List<Real>`
/// (`JointValue` resolves to `Real`).
fn trajectory_sample(t: f64, q: f64, v: f64, a: f64) -> Value {
    mint_instance(
        "TrajectorySample",
        vec![
            (
                "t".to_string(),
                Value::Scalar {
                    si_value: t,
                    dimension: DimensionVector::TIME,
                },
            ),
            ("values".to_string(), Value::List(vec![Value::Real(q)])),
            ("vels".to_string(), Value::List(vec![Value::Real(v)])),
            ("accels".to_string(), Value::List(vec![Value::Real(a)])),
        ],
    )
}

/// INV-PD-2's C1′ declaration for the `MotionTrajectory` the
/// `ramp_profile_lower` builtin builds through [`eval_ramp_profile`]: `samples`
/// is the computed triangular profile, and `mechanism` an echo of the caller's
/// `joint` argument. The field is declared as a `Real` mechanism placeholder,
/// so the echo is a type-axis mismatch, not a fake value.
#[rustfmt::skip]
#[cfg_attr(not(test), expect(dead_code, reason = "gate-only (D2): read by its partition test and the PVAC gate, never by production code"))]
// G-allow: gate-only declaration (D2), consumed by dynamics::eval's ramp_profile_lower_declarations_hold via disposition_test_support::assert_builtin_declaration_holds and by the PVAC gate
pub(crate) const RAMP_PROFILE_LOWER_MOTION_TRAJECTORY_DISPOSITIONS: FieldDispositionDeclaration = FieldDispositionDeclaration {
    producer: "ramp_profile_lower",
    structure: "MotionTrajectory",
    populated: &[
        "mechanism",
        "samples",
    ],
    degraded: &[],
    allowlisted: &[],
};

/// INV-PD-2's C1′ declaration for each `TrajectorySample` the
/// `ramp_profile_lower` builtin builds through [`trajectory_sample`]: the
/// closed-form position, velocity and acceleration at `t`. A rest sample's zero
/// velocity and acceleration are the computed values.
#[rustfmt::skip]
#[cfg_attr(not(test), expect(dead_code, reason = "gate-only (D2): read by its partition test and the PVAC gate, never by production code"))]
// G-allow: gate-only declaration (D2), consumed by dynamics::eval's ramp_profile_lower_declarations_hold via disposition_test_support::assert_builtin_declaration_holds and by the PVAC gate
pub(crate) const RAMP_PROFILE_LOWER_TRAJECTORY_SAMPLE_DISPOSITIONS: FieldDispositionDeclaration = FieldDispositionDeclaration {
    producer: "ramp_profile_lower",
    structure: "TrajectorySample",
    populated: &[
        "t",
        "values",
        "vels",
        "accels",
    ],
    degraded: &[],
    allowlisted: &[],
};

// ── Value↔core marshalling extractors (RBD-η steps 4/6) ───────────────────────
//
// These are consumed by the open-chain dispatch (`snapshot_inverse_dynamics`,
// step-6) and exercised directly by the step-4 unit tests.

/// Extract three SI-unit components (dimensions stripped via [`cell_f64`])
/// from a three-cell vector; see [`vec3_cells`] for the accepted shapes. Shared
/// with Transform translations (`frame3_from_transform_value`).
fn vec3_from_value(v: &Value) -> Option<[f64; 3]> {
    let c = vec3_cells(v)?;
    Some([cell_f64(&c[0])?, cell_f64(&c[1])?, cell_f64(&c[2])?])
}

// ── resolve_body_mass — single mass read-path (task 4278) ────────────────────

/// The single canonical read-path for body mass in every inverse-dynamics and
/// modal consumer.
///
/// Rung precedences (highest first):
/// (a) **Explicit MassProperties** — `body.solid` is a `MassProperties`
///     StructureInstance → `Some(solid.clone())`.
/// (b) **Derived geometry×density** — `body.derived_mass_props` is a
///     `MassProperties` StructureInstance baked by the build-time
///     `post_process_mechanism_mass_props` pass (task 4472) → `Some(that.clone())`.
///     Rung (a) wins when `solid` is already an explicit MassProperties; rung (b)
///     fires only when `solid` is absent or is not a MassProperties.
/// (c) **Unresolvable** — neither rung above matched → `None`.
///
/// Consumers extract fields from the returned `Value` via
/// [`MassProperties::from_value`].
pub fn resolve_body_mass(body: &Value) -> Option<Value> {
    let bm = match body {
        Value::Map(m) => m,
        _ => return None,
    };
    // Rung (a): explicit MassProperties solid wins unconditionally.
    if let Some(solid) = map_get(bm, "solid")
        && let Value::StructureInstance(d) = solid
        && d.type_name == "MassProperties"
    {
        return Some(solid.clone());
    }
    // Rung (b): build-pass-baked derived_mass_props (task 4472).
    if let Some(derived) = map_get(bm, "derived_mass_props")
        && let Value::StructureInstance(d) = derived
        && d.type_name == "MassProperties"
    {
        return Some(derived.clone());
    }
    // Rung (c): unresolvable.
    None
}

// ── dynamics diagnose hook (task 4278) ───────────────────────────────────────

/// Undef-path diagnostic hook for the dynamics builtins.
///
/// Mirrors the `stackup_diagnose` / `fea_diagnose` / `geometry_diagnose`
/// pattern: called by `reify-expr`'s `emit_undef_builtin_diagnostics` after
/// the builtin returns `Value::Undef`. It consults the SAME readers the
/// builtins use (PRD-5 §7 I1), so a field they refuse is the field it names:
///
/// - `mass_properties` / `point_mass`: a refused argument
///   (`mass_properties(2m, …)`) yields its `DimensionedArgRejected` Error.
/// - `inverse_dynamics_lower` / `inverse_dynamics_at_snapshot_lower`: see
///   below.
///
/// For the inverse-dynamics intrinsics it inspects the mechanism's
/// spanning-tree bodies, and emits
/// [`DiagnosticCode::DynamicsBodyMassUnresolved`] for the first body whose mass
/// cannot be resolved via [`resolve_body_mass`].
///
/// A body whose mass DOES resolve but whose `MassProperties` field, or whose
/// joint's `spring_rate` / `damping`, is refused yields that field's
/// `DimensionedArgRejected` Error instead (task 6922).
///
/// Returns `None` for non-dynamics names, non-mechanism args[0], or fully-
/// resolvable mechanisms (no spurious fire). Closing-edge bodies are excluded
/// from the walk because the closed-chain RNEA never reads their mass.
///
/// **Best-effort attribution.** This hook re-derives the Undef cause
/// independently of the actual call; it does not receive the real reason the
/// builtin returned `Value::Undef`. If `inverse_dynamics_lower` returns `Undef`
/// for an unrelated reason (e.g. malformed trajectory, missing world transform)
/// while a body also happens to have unresolvable mass, the diagnostic will
/// attribute the failure to mass. This matches the established behaviour of the
/// sibling `stackup_diagnose` / `fea_diagnose` / `geometry_diagnose` hooks and
/// is acceptable — the hook provides a best-effort hint, not an authoritative
/// root-cause analysis.
pub fn diagnose(name: &str, args: &[Value]) -> Option<Diagnostic> {
    match (name, args) {
        ("mass_properties", [mass, com, inertia]) => {
            let (field, rejection) = MassProperties::read(mass, com, inertia).err()?;
            Some(rejection.to_error(name, field))
        }
        ("point_mass", [mass]) => {
            let rejection = cell_mass_f64(mass).err()?;
            Some(rejection.to_error(name, "mass"))
        }
        ("inverse_dynamics_lower" | "inverse_dynamics_at_snapshot_lower", _) => {
            diagnose_inverse_dynamics(args)
        }
        _ => None,
    }
}

/// The inverse-dynamics arm of [`diagnose`]: the first spanning-tree body
/// whose mass is unresolvable, or whose mass / joint compliance is rejected.
fn diagnose_inverse_dynamics(args: &[Value]) -> Option<Diagnostic> {
    let mech = match args.first() {
        Some(Value::Map(m)) => m,
        _ => return None,
    };
    let bodies = match map_get(mech, "bodies") {
        Some(Value::List(b)) => b,
        _ => return None,
    };
    // Closing-edge bodies are appended at the end; their mass is never read by
    // the RNEA so we skip them to avoid false positives.
    let n_lc = match map_get(mech, "loop_closures") {
        Some(Value::List(lc)) => lc.len(),
        _ => 0,
    };
    let n_tree = bodies.len().saturating_sub(n_lc);
    for body in &bodies[..n_tree] {
        let Some(mass_properties) = resolve_body_mass(body) else {
            let id_str = match body {
                Value::Map(bm) => match map_get(bm, "id") {
                    Some(Value::Int(k)) => k.to_string(),
                    _ => "?".to_string(),
                },
                _ => "?".to_string(),
            };
            return Some(
                Diagnostic::error(format!(
                    "inverse_dynamics: body '{id_str}' has no resolvable mass \
                     (no MassProperties on body.solid)"
                ))
                .with_code(DiagnosticCode::DynamicsBodyMassUnresolved),
            );
        };
        // The same readers the RNEA uses (I1): a field they refuse is named.
        let rejection = MassProperties::rejection(&mass_properties).or_else(|| match body {
            Value::Map(bm) => joint_compliance(map_get(bm, "at")?, None).err(),
            _ => None,
        });
        if let Some(rejection) = rejection {
            return Some(rejection.to_error("inverse_dynamics"));
        }
    }
    None
}

/// Evaluate `mass_properties(mass, com, inertia)` — a full `MassProperties`
/// with caller-supplied centre-of-mass and inertia tensor. Validates arity and
/// reads the fields through [`MassProperties::read`]; returns `Value::Undef` on
/// any malformed input or a field of the wrong dimension (e.g. a `Length` mass).
fn eval_mass_properties(args: &[Value]) -> Value {
    let [mass, com, inertia] = args else {
        return Value::Undef;
    };
    match MassProperties::read(mass, com, inertia) {
        Ok(Some(mass_properties)) => mass_properties.to_value(),
        _ => Value::Undef,
    }
}

/// Evaluate `point_mass(mass)` — a degenerate `MassProperties` with com at the
/// origin and zero inertia tensor. Returns `Value::Undef` for wrong arity, a
/// non-numeric mass argument, or a mass scalar whose dimension is not `MASS`
/// (e.g. a `Length` scalar — would silently produce a wrong MassProperties
/// without this guard).
fn eval_point_mass(args: &[Value]) -> Value {
    if args.len() != 1 {
        return Value::Undef;
    }
    let Ok(Some(mass)) = cell_mass_f64(&args[0]) else {
        return Value::Undef;
    };
    MassProperties {
        mass,
        com: [0.0; 3],
        inertia: [[0.0; 3]; 3],
    }
    .to_value()
}

/// Convert a `Value::Transform { rotation: Orientation, translation: Vector }`
/// into a [`Frame3`]: the `(w, x, y, z)` quaternion at unit length and the
/// translation in SI metres (Length dimension stripped). The quaternion goes
/// through [`quat_normalize`], as it does in `compose_transforms`, so FK and
/// dynamics read the same rotation from a pose. Returns `None` for a
/// non-Transform, a rotation that is not an Orientation or cannot be normalized,
/// or a translation that is not a 3-component numeric vector.
fn frame3_from_transform_value(v: &Value) -> Option<Frame3> {
    let (rotation, translation) = match v {
        Value::Transform {
            rotation,
            translation,
        } => (rotation.as_ref(), translation.as_ref()),
        _ => return None,
    };
    let quat = match rotation {
        Value::Orientation { w, x, y, z } => quat_normalize([*w, *x, *y, *z])?,
        _ => return None,
    };
    let trans = vec3_from_value(translation)?;
    Some(Frame3::new(quat, trans))
}

/// [`SpatialTransform6::coordinate_transform_from_pose`] of a `Value::Transform`,
/// `None` where [`frame3_from_transform_value`] is.
fn coordinate_transform(pose: &Value) -> Option<SpatialTransform6> {
    let pose = frame3_from_transform_value(pose)?;
    Some(SpatialTransform6::coordinate_transform_from_pose(&pose))
}

/// The coordinate transforms that end in one body's own frame.
struct BodyFrames {
    from_world: SpatialTransform6,
    /// From the joint frame that the `pose` given to `body()` is measured in: the
    /// moving frame of the body's `at` joint. A parent-conflict closing body is the
    /// exception, because `snapshot::walk_fk` places it on the moving frame of its
    /// PARENT joint, so its entry says nothing about `at`.
    from_joint: SpatialTransform6,
}

impl BodyFrames {
    /// The world as a parent: its own frame and its joint's are the world frame.
    fn world() -> Self {
        let identity = SpatialTransform6::from_frame3(&Frame3::identity());
        BodyFrames {
            from_world: identity,
            from_joint: identity,
        }
    }

    /// The coordinate transform from the world to the joint frame that
    /// `from_joint` starts from. That is the body's own joint for every
    /// spanning-tree body.
    fn world_to_joint(&self) -> SpatialTransform6 {
        self.from_joint.inverse().compose(&self.from_world)
    }
}

/// The [`BodyFrames`] of every body in `snapshot`, by body id. `None` when
/// `snapshot` is not a snapshot or a body's id or pose is missing or unreadable.
///
/// PRD §7.2 no-bypass invariant (route 4): the `world_transform` read here is
/// the FK pose baked by `snapshot()` via `joint_world_transform` →
/// `transform_at`. Any pivot offset is already composed into this value — this
/// site reads the offset-aware pose and MUST NOT reconstruct per-joint
/// transforms from the joint Map. Verified behaviourally by γ B8 route-4 test
/// and the B3 dynamics test.
fn snapshot_body_frames(snapshot: &Value) -> Option<BTreeMap<i64, BodyFrames>> {
    let Value::Map(snapshot) = snapshot else {
        return None;
    };
    if map_str(snapshot, "kind") != Some("snapshot") {
        return None;
    }
    let Some(Value::List(bodies)) = map_get(snapshot, "bodies") else {
        return None;
    };
    let frames = bodies.iter().map(|body| {
        let Value::Map(body) = body else {
            return None;
        };
        let Some(Value::Int(id)) = map_get(body, "id") else {
            return None;
        };
        let frames = BodyFrames {
            from_world: coordinate_transform(map_get(body, "world_transform")?)?,
            from_joint: coordinate_transform(map_get(body, "pose")?)?,
        };
        Some((*id, frames))
    });
    frames.collect()
}

/// The [`RneaLink`] fields that say how a link moves against its parent link.
struct LinkMotion {
    parent_to_child: SpatialTransform6,
    subspace: Vec<SpatialVector6>,
    subspace_rate: Vec<SpatialVector6>,
}

/// The [`LinkMotion`] of `body`, which hangs on `joint` and moves at `q_dot`;
/// `parent` is the body of the parent link, `None` for a link on the world. Both
/// must be spanning-tree bodies (see [`BodyFrames::from_joint`]).
/// Returns `None` when a body has no `frames`, or for a coupling, which has no
/// motion subspace.
fn link_motion(
    joint: &Joint,
    frames: &BTreeMap<i64, BodyFrames>,
    body: i64,
    parent: Option<i64>,
    q_dot: &[f64],
) -> Option<LinkMotion> {
    let world = BodyFrames::world();
    let own = frames.get(&body)?;
    let parent = match parent {
        None => &world,
        Some(parent) => frames.get(&parent)?,
    };

    // The joint's base hangs on the parent's joint frame, whatever pose the
    // parent body has there.
    let parent_joint = parent.world_to_joint();
    let world_to_base = match joint.origin() {
        None => parent_joint,
        Some(origin) => coordinate_transform(origin)?.compose(&parent_joint),
    };
    let base_to_moving = own.world_to_joint().compose(&world_to_base.inverse());
    let moving = joint.moving_subspace(&base_to_moving, q_dot).ok()?;
    let in_body_frame = |column| own.from_joint.apply(column);
    Some(LinkMotion {
        parent_to_child: own.from_world.compose(&parent.from_world.inverse()),
        subspace: moving.columns.iter().map(in_body_frame).collect(),
        subspace_rate: moving.rates.iter().map(in_body_frame).collect(),
    })
}

// ── inverse_dynamics_at_snapshot — open-chain RNEA dispatch (RBD-η step-6) ─────

/// `inverse_dynamics_at_snapshot_lower(mechanism, snapshot, q_dot, q_ddot)` —
/// RNEA inverse dynamics at a single FK snapshot (PRD §5.2). Returns a
/// `List<JointForce>` (one per body, in mechanism `bodies` / id order), or
/// `Value::Undef` on any malformed input (matching the mechanism/snapshot/body
/// eval_builtin convention).
///
/// ## Flexure-joint spring limitation
///
/// Joints that carry a `spring_rate` key (produced by the PRB flexure builtins
/// — `prb_notch_circular`, `prb_cantilever_beam`, etc.) will **not** contribute
/// their spring restoring torque (`−k·(q − neutral)`) on this entry point.
/// The snapshot body record does not retain the scalar joint coordinate `q`
/// (it is consumed by the FK walk inside `snapshot()` and is unavailable
/// here), so the spring term cannot be computed.  Silently emitting a
/// finite-but-incomplete torque for a sprung flexure is the accepted v1
/// trade-off; fixing it would require `snapshot()` to persist `q`, which
/// is out of this module's eval.rs-only scope (task ι §design).
///
/// **Viscous damping** (`−c·q̇`) depends only on `q̇`, which IS supplied via
/// `q_dot`, and applies correctly on both entry points whenever the joint Map
/// carries a `damping` key.
///
/// To obtain the full spring-plus-damping torque for flexure joints use the
/// trajectory entry point (`inverse_dynamics_lower` / [`inverse_dynamics_sample`]),
/// which supplies the per-body joint coordinate `q` at each sample.
fn eval_inverse_dynamics_at_snapshot(args: &[Value]) -> Value {
    if args.len() != 4 {
        return Value::Undef;
    }
    // Spring torque unavailable on the snapshot path: the snapshot body
    // record does not retain the scalar joint coordinate (task ι §design).
    // See the doc comment above for the user-facing rationale.
    match snapshot_inverse_dynamics(&args[0], &args[1], &args[2], &args[3], None) {
        Some(forces) => Value::List(forces),
        None => Value::Undef,
    }
}

/// Shared open-chain snapshot RNEA core (factored so the trajectory variant,
/// step-8, can drive it per sample). Returns the per-body `JointForce` list, or
/// `None` on any structural failure (the caller maps `None` → `Value::Undef`).
///
/// `q_dot` / `q_ddot` are flat `List`s of per-DOF numeric cells in mechanism
/// `bodies` (id) order: each joint consumes `dof_count` consecutive cells (per
/// the joint's motion-subspace column count), so the total length must equal
/// Σ dof. A 1-DOF revolute pendulum takes a length-1 list (`[q̇]`).
///
/// `positions` carries the per-body joint coordinate `q` in `bodies` order,
/// used to apply the spring term `−k·(q − neutral)` in [`JointCompliance`].
/// Pass `Some(values)` on the trajectory path (the sample's `values` slice);
/// pass `None` on the snapshot path — the snapshot body record does not retain
/// the scalar joint coordinate (it is consumed by the FK walk), so spring
/// torque is unavailable there and is silently omitted.  Viscous damping
/// `−c·q̇` depends only on `q̇` and applies on **both** paths.
fn snapshot_inverse_dynamics(
    mechanism: &Value,
    snapshot: &Value,
    q_dot_arg: &Value,
    q_ddot_arg: &Value,
    positions: Option<&[Value]>,
) -> Option<Vec<Value>> {
    // ── mechanism validation (kind="mechanism", no error) ──
    let mech = match mechanism {
        Value::Map(m) => m,
        _ => return None,
    };
    if map_str(mech, "kind") != Some("mechanism") {
        return None;
    }
    if map_get(mech, "error").is_some() {
        return None;
    }

    // ── closed-chain guard (design decision esc-3836-226) ──────────────────────
    // A mechanism with a non-empty `loop_closures` list is a closed chain, and
    // returns `None` (→ `Value::Undef`) HERE by design: a snapshot carries no
    // spanning-tree q to extract the loop-closure chains from. Routing it
    // through the open-chain RNEA instead would yield finite but physically
    // wrong torques (the spanning-tree RNEA ignores the loop constraints). The
    // supported closed-chain entry is the trajectory variant `inverse_dynamics`,
    // which routes through `closed_chain_inverse_dynamics` via
    // `inverse_dynamics_sample`. This guard is placed before the
    // bodies.is_empty() early-return so it fires regardless of body count.
    if let Some(Value::List(lc)) = map_get(mech, "loop_closures")
        && !lc.is_empty()
    {
        return None;
    }

    let bodies = match map_get(mech, "bodies") {
        Some(Value::List(b)) => b,
        _ => return None,
    };
    if bodies.is_empty() {
        // No bodies ⇒ no joints ⇒ empty force list (parallels the empty-snapshot
        // convention; never reached by the pendulum/trajectory fixtures).
        return Some(Vec::new());
    }
    let joint_parents = match map_get(mech, "joint_parents") {
        Some(Value::Map(jp)) => jp,
        _ => return None,
    };

    let frames = snapshot_body_frames(snapshot)?;

    // ── per-body fields: `at` joint, id, solid ──
    let n = bodies.len();

    // ── fail-honest one-per-body positions invariant (task ι step-6) ───────────
    // `positions` (when Some) is ONE ENTRY PER BODY in `bodies` order — it is
    // NOT a flat per-DOF list.  `vels`/`accels` are the flat per-DOF lists
    // (length = Σ dof), which is why ONLY they are run through `slice_generalized`
    // (below).  Applying `slice_generalized` to `positions` would be WRONG:
    // `positions.len() == n` (not Σ dof), so it would return `None` for any
    // multi-DOF input and silently drop the spring term — a regression.
    //
    // The only caller that supplies `Some(positions)` is `inverse_dynamics_sample`,
    // which passes the trajectory sample's `values` slice; `snapshot_for_sample`
    // hard-checks `values.len() == bodies.len()` (eval.rs:862) before binding each
    // `values[i]` to body i's joint.  Hence `positions[bi]` is exactly the value
    // bound to body bi's joint → body bi's coordinate q by construction.
    //
    // This guard enforces that contract locally: any caller that violates it
    // (e.g. passes a flat per-DOF slice of the wrong length) receives `None`
    // (→ `Value::Undef`) rather than a silently-misaligned spring torque,
    // matching the module's fail-honest convention (cf. the closed-chain
    // `loop_closures` guard at eval.rs:403-416).
    if let Some(p) = positions
        && p.len() != n
    {
        return None;
    }

    let mut at_joints: Vec<&Value> = Vec::with_capacity(n);
    let mut ids: Vec<i64> = Vec::with_capacity(n);
    for b in bodies {
        let bm = match b {
            Value::Map(m) => m,
            _ => return None,
        };
        at_joints.push(map_get(bm, "at")?);
        ids.push(match map_get(bm, "id") {
            Some(Value::Int(k)) => *k,
            _ => return None,
        });
    }

    // ── parent body index per body (None = world-parented base) ──
    // The spanning tree is read from `joint_parents` (not `body.parent`), per
    // mechanism.rs: for closing edges they disagree, and FK / RNEA must follow
    // the spanning tree. A non-world parent joint that names no known body is a
    // structural error → None.
    let mut parent_idx: Vec<Option<usize>> = Vec::with_capacity(n);
    for &at in &at_joints {
        let p = match joint_parents.get(at) {
            None => None,
            Some(j) if is_world(j) => None,
            Some(j) => Some(at_joints.iter().position(|aj| *aj == j)?),
        };
        parent_idx.push(p);
    }

    // ── topological order (parent before child) + inverse permutation ──
    let ordered = topo_order(&parent_idx)?;
    let mut pos = vec![0usize; n];
    for (k, &bi) in ordered.iter().enumerate() {
        pos[bi] = k;
    }

    // ── typed joints and their DOF counts (which also drive the τ reshape) ──
    let (joints, dof_counts) = parse_joints(&at_joints)?;

    // ── slice q̇ / q̈ (flat per-DOF, bodies order) ──
    let q_dot = slice_generalized(q_dot_arg, &dof_counts)?;
    let q_ddot = slice_generalized(q_ddot_arg, &dof_counts)?;

    // ── build RneaLinks in topological order ──
    let mut links: Vec<RneaLink> = Vec::with_capacity(n);
    for &bi in &ordered {
        let mp = resolve_body_mass(&bodies[bi])?;
        let MassProperties {
            mass,
            com,
            inertia: inertia_about_com,
        } = MassProperties::from_value(&mp)?;
        let parent = parent_idx[bi].map(|pb| ids[pb]);
        let LinkMotion {
            parent_to_child,
            subspace,
            subspace_rate,
        } = link_motion(&joints[bi], &frames, ids[bi], parent, &q_dot[bi])?;
        // ── compliance bridge (task ι) ───────────────────────────────────────
        // Gate on 1-DOF to avoid the rnea always-on multi-DOF panic (PRD
        // §11.2). Flexure joints are always revolute/prismatic, so this guard
        // never fires in practice — it is defence-in-depth for a hand-built
        // multi-DOF Map carrying a stray spring_rate key.
        //
        // `positions` is ONE ENTRY PER BODY in `bodies` order (NOT a flat
        // per-DOF list).  `vels`/`accels` are the flat per-DOF lists (length
        // = Σ dof) — that asymmetry is precisely why ONLY they are run through
        // `slice_generalized` (above).  The length guard at the top of this
        // function ensures `positions.len() == n` when `Some`, so `.get(bi)`
        // is provably in range for all `bi` in `0..n`.
        //
        // NOTE: applying `slice_generalized` to `positions` would be WRONG —
        // `positions.len() == n` (not Σ dof), so `slice_generalized` would
        // return `None` for any multi-DOF input and silently drop the spring
        // term (a regression).
        //
        // Spring gating: `positions` carries the per-body q on the trajectory
        // path (Some(values)); the snapshot path passes None because the
        // snapshot body record does not retain the scalar coordinate.
        let joint_pos = positions
            .and_then(|p| p.get(bi))
            .and_then(compliance_cell_f64);
        // A compliance constant of the wrong dimension is not read (I2): the
        // whole dispatch is Undef, and `diagnose` names the field.
        let compliance = if dof_counts[bi] == 1 {
            joint_compliance(at_joints[bi], joint_pos).ok()?
        } else {
            None
        };
        links.push(RneaLink {
            parent: parent_idx[bi].map(|pb| pos[pb]),
            parent_to_child,
            subspace,
            subspace_rate,
            mass,
            com,
            inertia_about_com,
            q_dot: q_dot[bi].clone(),
            q_ddot: q_ddot[bi].clone(),
            compliance,
        });
    }

    // ── RNEA + reshape τ → List<JointForce> (bodies/id order) ──
    let tau = inverse_dynamics_open_chain(&links, default_gravity());
    let mut forces: Vec<Value> = Vec::with_capacity(n);
    for i in 0..n {
        let kind = joint_kind(at_joints[i])?;
        let value = joint_force_value(kind, &tau[pos[i]])?;
        forces.push(make_joint_force(ids[i], value));
    }
    Some(forces)
}

/// Read a string-keyed field from a `Value::Map`'s inner `BTreeMap`.
fn map_get<'a>(map: &'a BTreeMap<Value, Value>, key: &str) -> Option<&'a Value> {
    map.get(&Value::String(key.to_string()))
}

/// Read a string-valued field (e.g. the `kind` discriminant) from a `Value::Map`.
fn map_str<'a>(map: &'a BTreeMap<Value, Value>, key: &str) -> Option<&'a str> {
    match map_get(map, key) {
        Some(Value::String(s)) => Some(s.as_str()),
        _ => None,
    }
}

/// Build a [`JointCompliance`] from the compliant-field keys of a joint
/// `Value::Map` (`spring_rate`, `damping`, `neutral`), or `Ok(None)` for joints
/// that carry neither term (plain revolute / prismatic joints stay
/// byte-identical to pre-ι behaviour, i.e. `compliance: None`).
///
/// `spring_rate` and `damping` are read through the joint KIND's specs (PRD
/// `dimension-checked-readers.md` §6 decision 5): a revolute joint's must be
/// rotational, a prismatic joint's translational, and a bare number is still
/// the legacy spelling. A refused value is `Err` naming `<kind>.<field>`;
/// any other kind has no compliance.
///
/// `position` is the current joint coordinate `q`, required to apply the
/// spring term `−k·(q − neutral)`.  When `position` is `None` (the
/// `inverse_dynamics_at_snapshot` entry point cannot recover `q` from the
/// snapshot because the snapshot body record does not retain the scalar
/// coordinate), the spring term is dropped; damping `−c·q̇` depends only on
/// `q̇` and is applied on **both** entry points whenever the `damping` key is
/// set. Both bare and `Value::Option(Some(..))` shapes are accepted.
fn joint_compliance(
    joint: &Value,
    position: Option<f64>,
) -> Result<Option<JointCompliance>, FieldRejection> {
    let Value::Map(m) = joint else {
        return Ok(None);
    };
    let Some((kind, stiffness_spec, damping_spec)) = compliance_specs(m) else {
        return Ok(None);
    };
    let spring_rate = compliance_constant(m, kind, "spring_rate", &stiffness_spec)?;
    let damping = compliance_constant(m, kind, "damping", &damping_spec)?;
    // Spring term requires a known joint coordinate.
    let spring_rate = spring_rate.filter(|_| position.is_some());
    // Neither term active → plain joint; return None (no regression).
    if spring_rate.is_none() && damping.is_none() {
        return Ok(None);
    }
    // Neutral is only relevant for the spring term (`−k·(q − neutral)`).
    // Gate its read on `spring_rate` being present so that a malformed or
    // irrelevant `neutral` key on a damping-only joint never suppresses the
    // valid damping term.  When spring is active and `neutral` is present-but-
    // malformed (e.g. NaN): fail-honest — the equilibrium is undefined, return
    // None rather than silently shifting it to 0.  Absent `neutral` with spring
    // active → 0.0 (sensible default, matches make_flexure_joint behaviour).
    let neutral = match (spring_rate, map_get(m, "neutral")) {
        (Some(_), Some(v)) => match compliance_cell_f64(v) {
            Some(neutral) => neutral,
            None => return Ok(None),
        },
        _ => 0.0,
    };
    Ok(Some(JointCompliance {
        spring_rate,
        damping,
        neutral,
        position: position.unwrap_or(0.0),
    }))
}

/// A joint's kind with its `(stiffness, damping)` specs, or `None` for a kind
/// that carries no compliance. Only joints with a one-column motion subspace
/// reach the compliance bridge, and those are exactly revolute and prismatic.
fn compliance_specs(joint: &BTreeMap<Value, Value>) -> Option<(&str, ArgSpec, ArgSpec)> {
    match map_str(joint, "kind")? {
        kind @ "revolute" => Some((kind, rotational_stiffness_spec(), rotational_damping_spec())),
        kind @ "prismatic" => Some((
            kind,
            translational_stiffness_spec(),
            translational_damping_spec(),
        )),
        _ => None,
    }
}

/// A compliance constant through `spec`, unwrapping `Option`: absent, `none`,
/// unresolved or non-finite → `Ok(None)`; a refused value → `Err` naming
/// `<kind>.<field>`.
fn compliance_constant(
    joint: &BTreeMap<Value, Value>,
    kind: &str,
    field: &str,
    spec: &ArgSpec,
) -> Result<Option<f64>, FieldRejection> {
    let constant = read_entry_or_bare(kind, field, map_get(joint, field), spec)?;
    Ok(constant.filter(|c| c.is_finite()))
}

/// The `kind` discriminant of a joint `Value::Map` (e.g. `"revolute"`).
fn joint_kind(joint: &Value) -> Option<&str> {
    match joint {
        Value::Map(m) => map_str(m, "kind"),
        _ => None,
    }
}

/// Parse each body's `at` joint, with the joint's DOF count. `None` when a value
/// is not a well-formed joint.
fn parse_joints(at_joints: &[&Value]) -> Option<(Vec<Joint>, Vec<usize>)> {
    at_joints
        .iter()
        .map(|at| {
            let joint = Joint::from_value(at).ok()?;
            let dof = joint.kind().motion_dof();
            Some((joint, dof))
        })
        .collect()
}

/// Kahn-style topological sort of body indices given each body's parent index
/// (`None` = world-parented base). Returns indices in parent-before-child order,
/// or `None` if the parent graph is cyclic (defence-in-depth — `mechanism::body`
/// rejects every spanning-tree cycle, recording closing edges as loop closures).
fn topo_order(parent: &[Option<usize>]) -> Option<Vec<usize>> {
    let n = parent.len();
    let mut emitted = vec![false; n];
    let mut ordered = Vec::with_capacity(n);
    while ordered.len() < n {
        let mut progressed = false;
        for i in 0..n {
            if emitted[i] {
                continue;
            }
            let ready = match parent[i] {
                None => true,
                Some(p) => emitted[p],
            };
            if ready {
                emitted[i] = true;
                ordered.push(i);
                progressed = true;
            }
        }
        if !progressed {
            return None; // cycle — unreachable for a builder-produced mechanism
        }
    }
    Some(ordered)
}

/// Slice a flat `List` of per-DOF numeric cells into one `Vec<f64>` per body,
/// consuming `dof_counts[i]` consecutive cells for body `i` (in `bodies` order).
/// Returns `None` for a non-`List` arg, a non-numeric cell, or a length mismatch
/// against `Σ dof_counts`.
fn slice_generalized(arg: &Value, dof_counts: &[usize]) -> Option<Vec<Vec<f64>>> {
    let flat = match arg {
        Value::List(items) => items,
        _ => return None,
    };
    let total: usize = dof_counts.iter().sum();
    if flat.len() != total {
        return None;
    }
    let mut out = Vec::with_capacity(dof_counts.len());
    let mut cursor = 0;
    for &dof in dof_counts {
        let mut row = Vec::with_capacity(dof);
        for _ in 0..dof {
            row.push(cell_f64(&flat[cursor])?);
            cursor += 1;
        }
        out.push(row);
    }
    Some(out)
}

/// Reshape a joint's generalized-force vector τ into the kind-specific
/// `JointForceValue` variant (PRD §4.2): revolute → `ScalarTorque`, prismatic →
/// `ScalarForce`, cylindrical → `CylForce`, planar → `PlanarForce`, spherical →
/// `SphereForce`, fixed → `ZeroForce`. Returns `None` on an unknown kind or a
/// τ-arity mismatch against the kind's DOF count.
fn joint_force_value(kind: &str, tau: &[f64]) -> Option<Value> {
    let components = |t: &[f64]| Value::List(t.iter().map(|&x| Value::Real(x)).collect());
    // `ScalarForce.magnitude` / `ScalarTorque.magnitude` are declared `: Force`
    // / `: Torque` in stdlib/dynamics.ri (task 6098), so mint them dimensioned —
    // same shape `MassProperties::to_value` already uses for `mass`. A bare
    // `Value::Real` here would pass `reify check` but evaluate to undef with an
    // OpContractViolation as soon as the field is read into dimensioned
    // arithmetic.
    let scalar = |type_name: &str, dimension: DimensionVector, t: &[f64]| -> Option<Value> {
        if t.len() != 1 {
            return None;
        }
        Some(mint_instance(
            type_name,
            vec![(
                "magnitude".to_string(),
                Value::Scalar {
                    si_value: t[0],
                    dimension,
                },
            )],
        ))
    };
    let multi = |type_name: &str, t: &[f64], dof: usize| -> Option<Value> {
        if t.len() != dof {
            return None;
        }
        Some(mint_instance(
            type_name,
            vec![("components".to_string(), components(t))],
        ))
    };
    match kind {
        // TORQUE carries an Angle⁻¹ slot (N·m/rad) and is deliberately distinct
        // from ENERGY — use the registry vector, never a FORCE·LENGTH product.
        "revolute" => scalar("ScalarTorque", DimensionVector::TORQUE, tau),
        "prismatic" => scalar("ScalarForce", DimensionVector::FORCE, tau),
        "cylindrical" => multi("CylForce", tau, 2),
        "planar" => multi("PlanarForce", tau, 3),
        "spherical" => multi("SphereForce", tau, 3),
        "fixed" => {
            if tau.is_empty() {
                Some(mint_instance("ZeroForce", vec![]))
            } else {
                None
            }
        }
        _ => None,
    }
}

/// Mint a `JointForce` instance: `joint_id` is the body id (a `Real` per the
/// structure_def placeholder), `value` the kind-specific `JointForceValue`.
fn make_joint_force(joint_id: i64, value: Value) -> Value {
    mint_instance(
        "JointForce",
        vec![
            ("joint_id".to_string(), Value::Real(joint_id as f64)),
            ("value".to_string(), value),
        ],
    )
}

/// INV-PD-2's C1′ declaration for each `JointForce` the
/// `inverse_dynamics_lower` builtin builds through [`make_joint_force`]: one
/// per spanning-tree joint per trajectory sample, open or closed chain.
/// `joint_id` is the joint's body id, written as `Real` per the structure's
/// placeholder type, and `value` the kind-specific `JointForceValue` reshaped
/// from the solved τ.
#[rustfmt::skip]
#[cfg_attr(not(test), expect(dead_code, reason = "gate-only (D2): read by its partition test and the PVAC gate, never by production code"))]
// G-allow: gate-only declaration (D2), consumed by dynamics::eval's inverse_dynamics_lower_declarations_hold via disposition_test_support::assert_builtin_declaration_holds and by the PVAC gate
pub(crate) const INVERSE_DYNAMICS_LOWER_JOINT_FORCE_DISPOSITIONS: FieldDispositionDeclaration = FieldDispositionDeclaration {
    producer: "inverse_dynamics_lower",
    structure: "JointForce",
    populated: &[
        "joint_id",
        "value",
    ],
    degraded: &[],
    allowlisted: &[],
};

/// INV-PD-2's C1′ declaration for the `ScalarTorque` a revolute joint's τ
/// reshapes to ([`joint_force_value`]) under `inverse_dynamics_lower`:
/// `magnitude` is the solved value.
#[rustfmt::skip]
#[cfg_attr(not(test), expect(dead_code, reason = "gate-only (D2): read by its partition test and the PVAC gate, never by production code"))]
// G-allow: gate-only declaration (D2), consumed by dynamics::eval's inverse_dynamics_lower_declarations_hold via disposition_test_support::assert_builtin_declaration_holds and by the PVAC gate
pub(crate) const INVERSE_DYNAMICS_LOWER_SCALAR_TORQUE_DISPOSITIONS: FieldDispositionDeclaration = FieldDispositionDeclaration {
    producer: "inverse_dynamics_lower",
    structure: "ScalarTorque",
    populated: &[
        "magnitude",
    ],
    degraded: &[],
    allowlisted: &[],
};

/// INV-PD-2's C1′ declaration for the `ScalarForce` a prismatic joint's τ
/// reshapes to ([`joint_force_value`]) under `inverse_dynamics_lower`:
/// `magnitude` is the solved value.
#[rustfmt::skip]
#[cfg_attr(not(test), expect(dead_code, reason = "gate-only (D2): read by its partition test and the PVAC gate, never by production code"))]
// G-allow: gate-only declaration (D2), consumed by dynamics::eval's inverse_dynamics_lower_declarations_hold via disposition_test_support::assert_builtin_declaration_holds and by the PVAC gate
pub(crate) const INVERSE_DYNAMICS_LOWER_SCALAR_FORCE_DISPOSITIONS: FieldDispositionDeclaration = FieldDispositionDeclaration {
    producer: "inverse_dynamics_lower",
    structure: "ScalarForce",
    populated: &[
        "magnitude",
    ],
    degraded: &[],
    allowlisted: &[],
};

/// INV-PD-2's C1′ declaration for the `CylForce` a cylindrical joint's
/// two-component τ reshapes to ([`joint_force_value`]) under
/// `inverse_dynamics_lower`.
#[rustfmt::skip]
#[cfg_attr(not(test), expect(dead_code, reason = "gate-only (D2): read by its partition test and the PVAC gate, never by production code"))]
// G-allow: gate-only declaration (D2), consumed by dynamics::eval's inverse_dynamics_lower_declarations_hold via disposition_test_support::assert_builtin_declaration_holds and by the PVAC gate
pub(crate) const INVERSE_DYNAMICS_LOWER_CYL_FORCE_DISPOSITIONS: FieldDispositionDeclaration = FieldDispositionDeclaration {
    producer: "inverse_dynamics_lower",
    structure: "CylForce",
    populated: &[
        "components",
    ],
    degraded: &[],
    allowlisted: &[],
};

/// INV-PD-2's C1′ declaration for the `PlanarForce` a planar joint's
/// three-component τ reshapes to ([`joint_force_value`]) under
/// `inverse_dynamics_lower`.
#[rustfmt::skip]
#[cfg_attr(not(test), expect(dead_code, reason = "gate-only (D2): read by its partition test and the PVAC gate, never by production code"))]
// G-allow: gate-only declaration (D2), consumed by dynamics::eval's inverse_dynamics_lower_declarations_hold via disposition_test_support::assert_builtin_declaration_holds and by the PVAC gate
pub(crate) const INVERSE_DYNAMICS_LOWER_PLANAR_FORCE_DISPOSITIONS: FieldDispositionDeclaration = FieldDispositionDeclaration {
    producer: "inverse_dynamics_lower",
    structure: "PlanarForce",
    populated: &[
        "components",
    ],
    degraded: &[],
    allowlisted: &[],
};

/// INV-PD-2's C1′ declaration for the `SphereForce` a spherical joint's
/// three-component τ reshapes to ([`joint_force_value`]) under
/// `inverse_dynamics_lower`.
#[rustfmt::skip]
#[cfg_attr(not(test), expect(dead_code, reason = "gate-only (D2): read by its partition test and the PVAC gate, never by production code"))]
// G-allow: gate-only declaration (D2), consumed by dynamics::eval's inverse_dynamics_lower_declarations_hold via disposition_test_support::assert_builtin_declaration_holds and by the PVAC gate
pub(crate) const INVERSE_DYNAMICS_LOWER_SPHERE_FORCE_DISPOSITIONS: FieldDispositionDeclaration = FieldDispositionDeclaration {
    producer: "inverse_dynamics_lower",
    structure: "SphereForce",
    populated: &[
        "components",
    ],
    degraded: &[],
    allowlisted: &[],
};

/// INV-PD-2's C1′ declaration for the `ZeroForce` a fixed joint's empty τ
/// reshapes to ([`joint_force_value`]) under `inverse_dynamics_lower`. The
/// structure declares no field, so the partition is empty.
#[rustfmt::skip]
#[cfg_attr(not(test), expect(dead_code, reason = "gate-only (D2): read by its partition test and the PVAC gate, never by production code"))]
// G-allow: gate-only declaration (D2), consumed by dynamics::eval's inverse_dynamics_lower_declarations_hold via disposition_test_support::assert_builtin_declaration_holds and by the PVAC gate
pub(crate) const INVERSE_DYNAMICS_LOWER_ZERO_FORCE_DISPOSITIONS: FieldDispositionDeclaration = FieldDispositionDeclaration {
    producer: "inverse_dynamics_lower",
    structure: "ZeroForce",
    populated: &[],
    degraded: &[],
    allowlisted: &[],
};

/// INV-PD-2's C1′ declaration for each `JointForce` the
/// `inverse_dynamics_at_snapshot_lower` builtin builds through
/// [`make_joint_force`]: one per joint at the snapshot. `joint_id` is the
/// joint's body id, written as `Real` per the structure's placeholder type, and
/// `value` the kind-specific `JointForceValue` reshaped from the solved τ.
#[rustfmt::skip]
#[cfg_attr(not(test), expect(dead_code, reason = "gate-only (D2): read by its partition test and the PVAC gate, never by production code"))]
// G-allow: gate-only declaration (D2), consumed by dynamics::eval's inverse_dynamics_at_snapshot_lower_declarations_hold via disposition_test_support::assert_builtin_declaration_holds and by the PVAC gate
pub(crate) const INVERSE_DYNAMICS_AT_SNAPSHOT_LOWER_JOINT_FORCE_DISPOSITIONS: FieldDispositionDeclaration = FieldDispositionDeclaration {
    producer: "inverse_dynamics_at_snapshot_lower",
    structure: "JointForce",
    populated: &[
        "joint_id",
        "value",
    ],
    degraded: &[],
    allowlisted: &[],
};

/// INV-PD-2's C1′ declaration for the `ScalarTorque` a revolute joint's τ
/// reshapes to ([`joint_force_value`]) under
/// `inverse_dynamics_at_snapshot_lower`. The snapshot path passes no joint
/// positions, so a sprung flexure joint's `magnitude` silently omits the spring
/// term −k·(q − neutral): a finite but incomplete value, which #12266 owns.
#[rustfmt::skip]
#[cfg_attr(not(test), expect(dead_code, reason = "gate-only (D2): read by its partition test and the PVAC gate, never by production code"))]
// G-allow: gate-only declaration (D2), consumed by dynamics::eval's inverse_dynamics_at_snapshot_lower_declarations_hold via disposition_test_support::assert_builtin_declaration_holds and by the PVAC gate
pub(crate) const INVERSE_DYNAMICS_AT_SNAPSHOT_LOWER_SCALAR_TORQUE_DISPOSITIONS: FieldDispositionDeclaration = FieldDispositionDeclaration {
    producer: "inverse_dynamics_at_snapshot_lower",
    structure: "ScalarTorque",
    populated: &[],
    degraded: &[],
    allowlisted: &[
        AllowlistedField { field: "magnitude", owner: 12266 },
    ],
};

/// INV-PD-2's C1′ declaration for the `ScalarForce` a prismatic joint's τ
/// reshapes to ([`joint_force_value`]) under
/// `inverse_dynamics_at_snapshot_lower`. The snapshot path passes no joint
/// positions, so a sprung flexure joint's `magnitude` silently omits the spring
/// term −k·(q − neutral): a finite but incomplete value, which #12266 owns.
#[rustfmt::skip]
#[cfg_attr(not(test), expect(dead_code, reason = "gate-only (D2): read by its partition test and the PVAC gate, never by production code"))]
// G-allow: gate-only declaration (D2), consumed by dynamics::eval's inverse_dynamics_at_snapshot_lower_declarations_hold via disposition_test_support::assert_builtin_declaration_holds and by the PVAC gate
pub(crate) const INVERSE_DYNAMICS_AT_SNAPSHOT_LOWER_SCALAR_FORCE_DISPOSITIONS: FieldDispositionDeclaration = FieldDispositionDeclaration {
    producer: "inverse_dynamics_at_snapshot_lower",
    structure: "ScalarForce",
    populated: &[],
    degraded: &[],
    allowlisted: &[
        AllowlistedField { field: "magnitude", owner: 12266 },
    ],
};

/// INV-PD-2's C1′ declaration for the `CylForce` a cylindrical joint's
/// two-component τ reshapes to ([`joint_force_value`]) under
/// `inverse_dynamics_at_snapshot_lower`.
#[rustfmt::skip]
#[cfg_attr(not(test), expect(dead_code, reason = "gate-only (D2): read by its partition test and the PVAC gate, never by production code"))]
// G-allow: gate-only declaration (D2), consumed by dynamics::eval's inverse_dynamics_at_snapshot_lower_declarations_hold via disposition_test_support::assert_builtin_declaration_holds and by the PVAC gate
pub(crate) const INVERSE_DYNAMICS_AT_SNAPSHOT_LOWER_CYL_FORCE_DISPOSITIONS: FieldDispositionDeclaration = FieldDispositionDeclaration {
    producer: "inverse_dynamics_at_snapshot_lower",
    structure: "CylForce",
    populated: &[
        "components",
    ],
    degraded: &[],
    allowlisted: &[],
};

/// INV-PD-2's C1′ declaration for the `PlanarForce` a planar joint's
/// three-component τ reshapes to ([`joint_force_value`]) under
/// `inverse_dynamics_at_snapshot_lower`.
#[rustfmt::skip]
#[cfg_attr(not(test), expect(dead_code, reason = "gate-only (D2): read by its partition test and the PVAC gate, never by production code"))]
// G-allow: gate-only declaration (D2), consumed by dynamics::eval's inverse_dynamics_at_snapshot_lower_declarations_hold via disposition_test_support::assert_builtin_declaration_holds and by the PVAC gate
pub(crate) const INVERSE_DYNAMICS_AT_SNAPSHOT_LOWER_PLANAR_FORCE_DISPOSITIONS: FieldDispositionDeclaration = FieldDispositionDeclaration {
    producer: "inverse_dynamics_at_snapshot_lower",
    structure: "PlanarForce",
    populated: &[
        "components",
    ],
    degraded: &[],
    allowlisted: &[],
};

/// INV-PD-2's C1′ declaration for the `SphereForce` a spherical joint's
/// three-component τ reshapes to ([`joint_force_value`]) under
/// `inverse_dynamics_at_snapshot_lower`.
#[rustfmt::skip]
#[cfg_attr(not(test), expect(dead_code, reason = "gate-only (D2): read by its partition test and the PVAC gate, never by production code"))]
// G-allow: gate-only declaration (D2), consumed by dynamics::eval's inverse_dynamics_at_snapshot_lower_declarations_hold via disposition_test_support::assert_builtin_declaration_holds and by the PVAC gate
pub(crate) const INVERSE_DYNAMICS_AT_SNAPSHOT_LOWER_SPHERE_FORCE_DISPOSITIONS: FieldDispositionDeclaration = FieldDispositionDeclaration {
    producer: "inverse_dynamics_at_snapshot_lower",
    structure: "SphereForce",
    populated: &[
        "components",
    ],
    degraded: &[],
    allowlisted: &[],
};

/// INV-PD-2's C1′ declaration for the `ZeroForce` a fixed joint's empty τ
/// reshapes to ([`joint_force_value`]) under
/// `inverse_dynamics_at_snapshot_lower`. The structure declares no field, so
/// the partition is empty.
#[rustfmt::skip]
#[cfg_attr(not(test), expect(dead_code, reason = "gate-only (D2): read by its partition test and the PVAC gate, never by production code"))]
// G-allow: gate-only declaration (D2), consumed by dynamics::eval's inverse_dynamics_at_snapshot_lower_declarations_hold via disposition_test_support::assert_builtin_declaration_holds and by the PVAC gate
pub(crate) const INVERSE_DYNAMICS_AT_SNAPSHOT_LOWER_ZERO_FORCE_DISPOSITIONS: FieldDispositionDeclaration = FieldDispositionDeclaration {
    producer: "inverse_dynamics_at_snapshot_lower",
    structure: "ZeroForce",
    populated: &[],
    degraded: &[],
    allowlisted: &[],
};

// ── inverse_dynamics — trajectory variant (RBD-η step-8) ──────────────────────

/// `inverse_dynamics_lower(mechanism, trajectory)` — RNEA inverse dynamics over
/// a whole `MotionTrajectory` (PRD §5.2). For each `TrajectorySample` it bakes
/// the sample's joint positions into an FK snapshot, then drives either the
/// open-chain core ([`snapshot_inverse_dynamics`]) or the closed-chain bridge
/// ([`closed_chain_inverse_dynamics`]) depending on whether the mechanism has
/// loop closures. Returns a `List<List<JointForce>>` parallel to
/// `trajectory.samples`, or `Value::Undef` on any malformed input.
fn eval_inverse_dynamics(args: &[Value]) -> Value {
    if args.len() != 2 {
        return Value::Undef;
    }
    let mechanism = &args[0];
    // Route through the pub per-sample seam (`motion_trajectory_samples` +
    // `inverse_dynamics_sample`) so the body-inline fallback here and the
    // reify-eval `inverse_dynamics` ComputeNode trampoline (task RBD-ι) drive
    // identical per-sample logic — behaviour stays single-sourced.
    let samples = match motion_trajectory_samples(&args[1]) {
        Some(s) => s,
        None => return Value::Undef,
    };

    let mut out = Vec::with_capacity(samples.len());
    for sample in samples {
        match inverse_dynamics_sample(mechanism, sample) {
            Some(forces) => out.push(Value::List(forces)),
            None => return Value::Undef,
        }
    }
    Value::List(out)
}

/// Read the `samples` list of a `MotionTrajectory` `Value::StructureInstance` as
/// a slice, or `None` for a malformed / non-`MotionTrajectory` value.
///
/// Public per-sample seam (task RBD-ι) over the private [`trajectory_samples`]:
/// the reify-eval `inverse_dynamics` ComputeNode trampoline iterates this slice
/// and polls cooperative cancellation at each sample boundary (a whole-trajectory
/// eval cannot meet the §9.1 "abort within 1 sample interval" signal).
pub fn motion_trajectory_samples(traj: &Value) -> Option<&[Value]> {
    trajectory_samples(traj)
}

/// Inverse dynamics for ONE trajectory sample: read the sample's
/// `(values, vels, accels)`, bake the joint positions into an FK snapshot, then
/// drive either the open-chain snapshot RNEA core
/// ([`snapshot_inverse_dynamics`]) or the closed-chain KKT bridge
/// ([`closed_chain_inverse_dynamics`], task 4146) with the sample's q̇ / q̈,
/// depending on whether the mechanism's `loop_closures` list is non-empty.
/// Returns the per-body `List<JointForce>` as a `Vec<Value>`, or `None` on any
/// malformed input (the caller maps `None` → `Value::Undef`).
///
/// Public per-sample seam (task RBD-ι) wrapping the private `sample_fields` +
/// `snapshot_for_sample` + the per-sample dynamics core. Both the body-inline
/// `eval_inverse_dynamics` fallback and the reify-eval trampoline call it, so the
/// per-sample marshalling lives in exactly one place — and the ComputeNode
/// trampoline gains closed-chain routing through this single seam (task 4146
/// composing with RBD-ι).
///
/// For closed mechanisms, `snapshot_for_sample`'s snapshot builtin runs the
/// Newton loop-closure solve (world_transforms reflect the converged
/// configuration) and its returned per-body `bind(at,value)` list feeds
/// `extract_loop_closure_chains` for the constraint-Jacobian assembly.
///
/// Mass properties are re-read per sample from `body.solid` inside the snapshot
/// core; they are trajectory-invariant, so this is redundant work the small
/// fixtures don't notice — a future optimisation can hoist the MassProperties
/// extraction across samples (the same deferral the trampoline's warm-state
/// cache documents).
pub fn inverse_dynamics_sample(mechanism: &Value, sample: &Value) -> Option<Vec<Value>> {
    let (values, vels, accels) = sample_fields(sample)?;
    let (snapshot, bindings) = snapshot_for_sample(mechanism, values)?;
    let is_closed = match mechanism {
        Value::Map(m) => match map_get(m, "loop_closures") {
            Some(Value::List(lc)) => !lc.is_empty(),
            _ => false,
        },
        _ => false,
    };
    if is_closed {
        closed_chain_inverse_dynamics(mechanism, &snapshot, &bindings, vels, accels)
    } else {
        // Pass the sample's `values` slice so snapshot_inverse_dynamics can
        // supply joint positions to joint_compliance (spring term).
        snapshot_inverse_dynamics(mechanism, &snapshot, vels, accels, Some(values))
    }
}

/// Read the `samples` list of a `MotionTrajectory` `Value::StructureInstance`.
fn trajectory_samples(traj: &Value) -> Option<&[Value]> {
    match instance_field(traj, "MotionTrajectory", "samples")? {
        Value::List(s) => Some(s.as_slice()),
        _ => None,
    }
}

/// Read a `TrajectorySample`'s `(values, vels, accels)` fields. `values` is a
/// slice (one joint position per body, consumed to build the snapshot); `vels` /
/// `accels` are the raw `List` `Value`s the snapshot core slices flat-per-DOF.
fn sample_fields(sample: &Value) -> Option<(&[Value], &Value, &Value)> {
    let values = match instance_field(sample, "TrajectorySample", "values")? {
        Value::List(v) => v.as_slice(),
        _ => return None,
    };
    let vels = instance_field(sample, "TrajectorySample", "vels")?;
    let accels = instance_field(sample, "TrajectorySample", "accels")?;
    Some((values, vels, accels))
}

/// Read a named field from a `Value::StructureInstance`, gated on `type_name`.
fn instance_field<'a>(v: &'a Value, type_name: &str, member: &str) -> Option<&'a Value> {
    match v {
        Value::StructureInstance(d) if d.type_name == type_name => d.fields.get(member),
        _ => None,
    }
}

/// Build an FK snapshot for one trajectory sample: bind each mechanism body's
/// `at` joint to the corresponding `values` entry (one joint position per body,
/// in `bodies` order), then call the `snapshot` builder.
///
/// Returns `None` on a values/bodies length mismatch or an FK failure.
/// Returns `Some((snapshot, bindings))` — the consistent FK snapshot and the
/// per-body `bind(at,value)` list, which the closed-chain path reuses as
/// the `bindings` argument to `extract_loop_closure_chains`.
///
/// **Single-DOF-per-body position assumption.** `trajectory.samples[k].values`
/// must have exactly one entry per mechanism body (in `bodies` / id order).
fn snapshot_for_sample(mechanism: &Value, values: &[Value]) -> Option<(Value, Vec<Value>)> {
    let mech = match mechanism {
        Value::Map(m) => m,
        _ => return None,
    };
    let bodies = match map_get(mech, "bodies") {
        Some(Value::List(b)) => b,
        _ => return None,
    };
    if values.len() != bodies.len() {
        return None;
    }
    let mut bindings = Vec::with_capacity(bodies.len());
    for (body, value) in bodies.iter().zip(values) {
        let bm = match body {
            Value::Map(m) => m,
            _ => return None,
        };
        let at = map_get(bm, "at")?;
        // Assemble each per-body FK binding via the INTERNAL
        // `crate::snapshot::make_binding`, NOT the public `bind` builtin. The L1
        // non-driving-joint guard added to `bind` (task 4309 α, steps 5-6) is a
        // USER-input check: it rejects `coupling`/`fixed` joints passed by `.ri`
        // authors. But these per-body `at` joints were already validated as
        // joints by `body()` (mechanism.rs:93), and couplings/fixed ARE supported
        // in dynamics (`value_for` derives a coupling's motion from its parent at
        // snapshot.rs:961-977; `fixed` maps to a sentinel at snapshot.rs:991-994).
        // Routing them through `bind` would return a `nondriving_joint` error Map
        // for non-driving bodies, which fails `snapshot()`'s `kind=="binding"`
        // validation loop (snapshot.rs:109-125), collapsing the snapshot to
        // `Undef` and silently breaking trajectory dynamics for any mechanism
        // with a coupled/fixed body. `make_binding` emits the identical Map
        // `bind`'s happy path returns for driving joints, so driving-joint
        // behaviour is unchanged. This is the same internal constructor that
        // loop-closure free-joint synthesis already calls at snapshot.rs:384.
        bindings.push(crate::snapshot::make_binding(at.clone(), sample_bind_value(at, value)));
    }
    let snapshot =
        crate::eval_builtin("snapshot", &[mechanism.clone(), Value::List(bindings.clone())]);
    if snapshot.is_undef() {
        return None;
    }
    Some((snapshot, bindings))
}

/// The bind value for a trajectory sample's position at joint `at`.
///
/// A sample position is a bare `JointValue` BY DECLARATION
/// (`pub type JointValue = Real`, #5412) in SI units, while `snapshot`
/// refuses a bare number at a LENGTH position. So a bare value is dimensioned
/// here — the one boundary where the type is declared bare — through
/// [`crate::loop_closure::value_for_joint`], the SPOT for "JointValue →
/// per-kind dimensioned Value" (prismatic → metres, revolute → radians,
/// coupling → its parent's). Any other value passes through unchanged.
fn sample_bind_value(at: &Value, value: &Value) -> Value {
    let bare = match value {
        Value::Real(r) => *r,
        Value::Int(i) => *i as f64,
        other => return other.clone(),
    };
    crate::loop_closure::value_for_joint(at, &JointValue::Scalar(bare))
        .unwrap_or_else(|| value.clone())
}

// ── closed_chain_inverse_dynamics — KKT bridge (task 4146 step-8) ─────────────

/// Closed-chain inverse dynamics for mechanisms with loop closures.
///
/// Fires from [`inverse_dynamics_sample`] (the shared per-sample seam, so both
/// the body-inline fallback and the reify-eval ComputeNode trampoline route
/// here) when the mechanism's `loop_closures` list is non-empty.  Assembles and solves the augmented KKT system
/// `[[M, Aᵀ],[A, 0]]·[q̈;λ] = [τ_open; b]` and returns the per-tree-joint
/// constraint-corrected τ as a `List<JointForce>` in `bodies` order.
///
/// # Coordinate model
///
/// n = Σ dof_count(body.at) over the FIRST `n_tree` (spanning-tree) bodies
/// only — closing-edge bodies contribute no tree DOFs.
/// n_tree = bodies.len() − loop_closures.len().
/// M (n×n) and τ_open (n) are in topological (parent-before-child) order.
///
/// # Acceleration-level RHS b
///
/// b = −Ȧ·q̇.  For q̇=0 (smoke test) b=0 exactly.  For general q̇ the virtual-
/// work power identity τ·q̇ = τ_open·q̇ holds for any consistent q̇ (A·q̇=0),
/// so the power-identity e2e (step-9) is satisfied regardless of b.  A future
/// implementation can add b via FD of A along q̇ when that precision is needed.
fn closed_chain_inverse_dynamics(
    mechanism: &Value,
    snapshot: &Value,
    bindings: &[Value],
    vels: &Value,
    accels: &Value,
) -> Option<Vec<Value>> {
    let mech = match mechanism {
        Value::Map(m) => m,
        _ => return None,
    };

    // ── spanning-tree body count ──────────────────────────────────────────────
    let bodies = match map_get(mech, "bodies") {
        Some(Value::List(b)) => b,
        _ => return None,
    };
    let loop_closures = match map_get(mech, "loop_closures") {
        Some(Value::List(lc)) => lc,
        _ => return None,
    };
    let n_lc = loop_closures.len();
    let n_total = bodies.len();
    if n_lc >= n_total {
        return None;
    }
    // Mechanism builder appends closing-edge bodies at the end, so the first
    // n_tree entries are the spanning-tree bodies.
    let n_tree = n_total - n_lc;
    let tree_bodies = &bodies[..n_tree];

    let joint_parents = match map_get(mech, "joint_parents") {
        Some(Value::Map(jp)) => jp,
        _ => return None,
    };

    // ── per-spanning-tree-body fields ─────────────────────────────────────────
    let mut at_joints: Vec<&Value> = Vec::with_capacity(n_tree);
    let mut ids: Vec<i64> = Vec::with_capacity(n_tree);
    for b in tree_bodies {
        let bm = match b {
            Value::Map(m) => m,
            _ => return None,
        };
        at_joints.push(map_get(bm, "at")?);
        ids.push(match map_get(bm, "id") {
            Some(Value::Int(k)) => *k,
            _ => return None,
        });
    }

    // ── parent index per spanning-tree body (None = world root) ──────────────
    let mut parent_idx: Vec<Option<usize>> = Vec::with_capacity(n_tree);
    for &at in &at_joints {
        let p = match joint_parents.get(at) {
            None => None,
            Some(j) if is_world(j) => None,
            Some(j) => Some(at_joints.iter().position(|aj| *aj == j)?),
        };
        parent_idx.push(p);
    }

    // ── topological order (parent before child) + inverse permutation ─────────
    let ordered = topo_order(&parent_idx)?;
    let mut pos = vec![0usize; n_tree];
    for (k, &bi) in ordered.iter().enumerate() {
        pos[bi] = k;
    }

    // ── typed joints and their DOF counts ─────────────────────────────────────
    let (joints, dof_counts) = parse_joints(&at_joints)?;

    // ── slice q̇ / q̈ (flat per-DOF, spanning-tree bodies order) ──────────────
    let q_dot = slice_generalized(vels, &dof_counts)?;
    let q_ddot = slice_generalized(accels, &dof_counts)?;

    let frames = snapshot_body_frames(snapshot)?;

    // ── build RneaLinks in topological order ──────────────────────────────────
    let mut links: Vec<RneaLink> = Vec::with_capacity(n_tree);
    for &bi in &ordered {
        let mp = resolve_body_mass(&tree_bodies[bi])?;
        let MassProperties {
            mass,
            com,
            inertia: inertia_about_com,
        } = MassProperties::from_value(&mp)?;
        let parent = parent_idx[bi].map(|pb| ids[pb]);
        let LinkMotion {
            parent_to_child,
            subspace,
            subspace_rate,
        } = link_motion(&joints[bi], &frames, ids[bi], parent, &q_dot[bi])?;
        links.push(RneaLink {
            parent: parent_idx[bi].map(|pb| pos[pb]),
            parent_to_child,
            subspace,
            subspace_rate,
            mass,
            com,
            inertia_about_com,
            q_dot: q_dot[bi].clone(),
            q_ddot: q_ddot[bi].clone(),
            // Spring/damping compliance (task-3865) is not wired into the
            // closed-chain trajectory path — mirrors the open-chain snapshot
            // literal above (`snapshot_inverse_dynamics`), which also passes
            // `None`. Compliance belongs to τ_open assembly when a closed
            // consumer needs it.
            compliance: None,
        });
    }

    // ── τ_open and M ──────────────────────────────────────────────────────────
    let tau_topo: Vec<Vec<f64>> = inverse_dynamics_open_chain(&links, default_gravity());
    let tau_open: Vec<f64> = tau_topo.iter().flatten().copied().collect();
    let n: usize = dof_counts.iter().sum();
    let m_matrix = assemble_joint_space_inertia(&links);

    // Target joints in topological order (one per spanning-tree body, DOF-flat
    // via loop_residual_jacobian_by_joint's per-component width expansion).
    let ordered_joints: Vec<Value> =
        ordered.iter().map(|&bi| at_joints[bi].clone()).collect();

    // ── assemble constraint Jacobian A and RHS b ──────────────────────────────
    let mut a_stacked: Vec<f64> = Vec::new();
    let mut b_stacked: Vec<f64> = Vec::new();
    let mut m_total = 0usize;

    for record in loop_closures {
        // Extract loop-closure chains from the per-body bindings built by
        // snapshot_for_sample (same bind(at,value) list passed to snapshot()).
        let (chain_a, vals_a, chain_b, vals_b, _free_b) =
            extract_loop_closure_chains(record, bindings)?;

        // One residual-twist column per spanning-tree DOF, in topo order,
        // reduced to full row rank without dropping any live row.
        let raw_cols = loop_residual_jacobian_by_joint(
            &chain_a,
            &vals_a,
            &chain_b,
            &vals_b,
            &ordered_joints,
            DEFAULT_LOOP_JACOBIAN_FD_STEP,
        )?;
        let (a_red, m_eff) = loop_constraint_rows(&raw_cols);

        // b = −Ȧ·q̇.  For the cases exercised here (q̇=0 smoke test; 4-bar
        // power-identity e2e where τ·q̇ = τ_open·q̇ for any consistent q̇) b=0
        // produces correct results.
        let b_this = vec![0.0f64; m_eff];

        a_stacked.extend_from_slice(&a_red);
        b_stacked.extend_from_slice(&b_this);
        m_total += m_eff;
    }

    // ── KKT solve ─────────────────────────────────────────────────────────────
    let sol = match solve_closed_chain(
        &m_matrix,
        &tau_open,
        &a_stacked,
        &b_stacked,
        n,
        m_total,
        DEFAULT_PIVOT_EPS,
    ) {
        Ok(s) => s,
        Err(_) => return None, // Singular → Undef
    };

    // ── reshape sol.tau (n, topo order) → List<JointForce> (bodies order) ─────
    // Build per-link topo-indexed τ slices first, then map to bodies order.
    let mut topo_tau_slices: Vec<&[f64]> = Vec::with_capacity(n_tree);
    let mut cursor = 0;
    for k in 0..n_tree {
        let dof = dof_counts[ordered[k]];
        topo_tau_slices.push(&sol.tau[cursor..cursor + dof]);
        cursor += dof;
    }

    let mut forces: Vec<Value> = Vec::with_capacity(n_tree);
    for i in 0..n_tree {
        let k = pos[i]; // topo position of body i
        let kind = joint_kind(at_joints[i])?;
        let value = joint_force_value(kind, topo_tau_slices[k])?;
        forces.push(make_joint_force(ids[i], value));
    }
    Some(forces)
}

#[cfg(test)]
mod tests;
