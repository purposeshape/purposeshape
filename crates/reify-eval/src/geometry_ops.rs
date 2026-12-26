// Geometry operations: the child module declarations (`compile`, `args`, `pose`,
// `query`, `kinematic`, `selector_eval`, `symbolic_cell_mint`) and the
// placed-realization walk partition (`walk_placed_realizations`,
// `surface_subtree` and their helpers).

use std::collections::{BTreeMap, HashMap, HashSet};

use reify_core::Diagnostic;
use reify_ir::{GeometryHandleId, GeometryKernel, KernelHandle, KernelId};

use crate::kernel_owner::resolve_owning_kernel_name;
use crate::op_env::OpEnv;
use self::pose::{
    compose_pose_pair, decompose_transform_to_arrays, diagnose_pose_composition_failure,
    eval_auto_sub_pose, eval_sub_pose, push_pose_diagnostic_deduped,
};
use self::args::named::{
    DEGENERATE_ANGLE_RAD, DEGENERATE_LENGTH_M, decode_axis, eval_named_arg, labelled,
    required_angle_arg, required_direction_arg, required_length_point3_arg, required_length_value,
    required_resolved_arg,
};

pub(crate) mod symbolic_cell_mint;
pub(crate) mod args;
pub(crate) mod pose;
pub(crate) mod query;
pub(crate) mod kinematic;
pub(crate) mod selector_eval;
pub(crate) mod compile;

// ── L5 Axis-3 fn-table dispatch ─────────────────────────────────────────────
//
// Free fn versions of each compile_geometry_op match arm, fn-type aliases
// for each family, static dispatch tables, and lookup helpers.
// Wired into compile_geometry_op via lookup_X dispatch (step-4).

// ── resolve_geom_ref_impl (free-fn version) ──────────────────────────────────

fn resolve_geom_ref_impl(
    r: &reify_compiler::GeomRef,
    step_handles: &[GeometryHandleId],
    named_steps: &HashMap<String, reify_ir::KernelHandle>,
) -> Result<GeometryHandleId, String> {
    match r {
        reify_compiler::GeomRef::Step(idx) => step_handles
            .get(*idx)
            .copied()
            .filter(|h| *h != GeometryHandleId::INVALID)
            .ok_or_else(|| {
                format!(
                    "unresolvable GeomRef::Step({}) — index out of bounds or INVALID handle",
                    idx
                )
            }),
        reify_compiler::GeomRef::Sub(name) => {
            debug_assert!(
                name.matches('.').count() <= 1
                    && !name.starts_with('.')
                    && !name.ends_with('.'),
                "GeomRef::Sub key '{}' is malformed: must be bare (0 dots, \
                 sibling realization) or compound (exactly 1 dot 'sub.member', \
                 cross-sub reference)",
                name
            );
            named_steps
                .get(name)
                .map(|kh| kh.id)
                .filter(|h| *h != GeometryHandleId::INVALID)
                .ok_or_else(|| {
                    format!(
                        "unresolvable GeomRef::Sub('{}') — no such named sub-reference in scope",
                        name
                    )
                })
        }
        // TODO(#5426): per-instance lazy realization (PRD uniform-member-access M3) resolves this endpoint.
        reify_compiler::GeomRef::InstanceMember(m) => Err(instance_member_not_yet_realized(m)),
    }
}

/// The loud interim refusal for an instance geometry member: the compiler
/// accepts it in geometry position, but nothing realizes it yet. An `Err`, so
/// the caller reports exactly one Error — never a panic or a fabricated handle.
fn instance_member_not_yet_realized(m: &reify_compiler::InstanceMemberRef) -> String {
    format!(
        "geometry member '{}' of let-constructed instance '{}' cannot be realized yet — \
         instance geometry members are accepted in geometry position but not yet realized",
        m.member,
        m.instance_path.join(".")
    )
}

// ── fn-type aliases ──────────────────────────────────────────────────────────

type SweepCompileFn = fn(
    kind: &reify_compiler::SweepKind,
    profiles: &[reify_compiler::GeomRef],
    step_handles: &[GeometryHandleId],
    named_steps: &HashMap<String, reify_ir::KernelHandle>,
    args: &[(String, reify_ir::CompiledExpr)],
    env: &OpEnv<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<reify_ir::GeometryOp, String>;

// ── Sweep fns ─────────────────────────────────────────────────────────────────

#[allow(clippy::too_many_arguments)]
fn sweep_loft(
    _kind: &reify_compiler::SweepKind,
    profiles: &[reify_compiler::GeomRef],
    step_handles: &[GeometryHandleId],
    named_steps: &HashMap<String, reify_ir::KernelHandle>,
    _args: &[(String, reify_ir::CompiledExpr)],
    _env: &OpEnv<'_>,
    _diagnostics: &mut Vec<Diagnostic>,
) -> Result<reify_ir::GeometryOp, String> {
    let resolved: Result<Vec<GeometryHandleId>, String> = profiles
        .iter()
        .map(|r| resolve_geom_ref_impl(r, step_handles, named_steps))
        .collect();
    Ok(reify_ir::GeometryOp::Loft {
        profiles: resolved?,
    })
}

#[allow(clippy::too_many_arguments)]
fn sweep_extrude(
    kind: &reify_compiler::SweepKind,
    profiles: &[reify_compiler::GeomRef],
    step_handles: &[GeometryHandleId],
    named_steps: &HashMap<String, reify_ir::KernelHandle>,
    args: &[(String, reify_ir::CompiledExpr)],
    env: &OpEnv<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<reify_ir::GeometryOp, String> {
    let profile_handle = resolve_geom_ref_impl(
        profiles
            .first()
            .ok_or_else(|| "no profile GeomRef supplied".to_string())?,
        step_handles,
        named_steps,
    )?;
    // R7 LENGTH chokepoint (task 5744, units-length γ). Before this gate a
    // bare `distance` was read as SI METRES by `Value::as_f64`, and the only
    // guard below is a degeneracy floor a 1000×-too-large value sails past.
    let distance = required_length_value(
        "distance",
        kind,
        args,
        env,
        diagnostics,
    )?;
    // RETAINED as defence-in-depth, not dead code: the near-zero arm is still
    // reachable (a finite 0 is ACCEPTED by the units gate — D1 does not
    // special-case it). Post-γ the NON-FINITE sub-condition and the `None` arm
    // are unreachable *through* `compile_geometry_op`, because
    // `accept_length_value` rejects a non-finite Length and only a numeric
    // Length reaches here; they are kept for C2's corollary — any future
    // caller that bypasses the funnel still meets a guard.
    match distance.as_f64() {
        Some(v) if v.is_finite() && v.abs() >= DEGENERATE_LENGTH_M => {}
        Some(v) => {
            diagnostics.push(Diagnostic::warning(format!(
                "extrude dropped: distance={} is degenerate \
                 (|distance| must be finite and >= 1e-12 m)",
                v
            )));
            return Err(format!("extrude distance is degenerate: {}", v));
        }
        None => return Err("extrude distance is non-numeric".into()),
    }
    Ok(reify_ir::GeometryOp::Extrude {
        profile: profile_handle,
        distance,
    })
}

#[allow(clippy::too_many_arguments)]
fn sweep_revolve(
    kind: &reify_compiler::SweepKind,
    profiles: &[reify_compiler::GeomRef],
    step_handles: &[GeometryHandleId],
    named_steps: &HashMap<String, reify_ir::KernelHandle>,
    args: &[(String, reify_ir::CompiledExpr)],
    env: &OpEnv<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<reify_ir::GeometryOp, String> {
    let profile_handle = resolve_geom_ref_impl(
        profiles
            .first()
            .ok_or_else(|| "no profile GeomRef supplied".to_string())?,
        step_handles,
        named_steps,
    )?;
    // Every argument is EVALUATED before the first `?`, and the first `Err` in
    // source order is returned, so a bare origin still reports before a bad
    // direction (the task-5623 precedence). Only the DIMENSION gates push a
    // diagnostic of their own, so the origin's components (in either spelling)
    // and the angle are what an author sees all of in one build. An unresolved
    // or undecodable Direction or Axis is reported only through its `Err`, so
    // it surfaces once nothing before it fails. The angle must be reached even
    // when the axis fails; the units closure guard can fill only scalars, so it
    // observes the angle gate through exactly that.
    //
    // The axis comes in two spellings, told apart by the presence of `axis`:
    // `revolve(profile, axis, angle)` takes an Axis datum, and
    // `revolve(profile, origin, direction, angle)` (also revolve_full's
    // lowering) a Point3 origin beside a Direction. Neither has a magnitude to
    // check: a Direction is unit by construction.
    let axis = if args.iter().any(|(n, _)| n == "axis") {
        required_resolved_arg("axis", kind, args, env, diagnostics)
            .and_then(|axis| decode_axis(&axis, kind, diagnostics))
    } else {
        let origin = required_length_point3_arg(
            "origin",
            ["ox", "oy", "oz"],
            kind,
            args,
            env,
            diagnostics,
        );
        let direction = required_direction_arg(
            "direction",
            kind,
            args,
            env,
            diagnostics,
        );
        origin.and_then(|origin| direction.map(|direction| (origin, direction.components())))
    };
    // The DIMENSION gate runs BEFORE the degeneracy check below, deliberately:
    // a bare `0` is both bare and degenerate, and reporting it as "angle is
    // degenerate" would send the author to fix the wrong thing. Pinned by
    // `compile_geometry_op_revolve_bare_zero_reports_units_not_degeneracy`.
    let angle_rad = required_angle_arg(
        "angle",
        kind,
        args,
        env,
        diagnostics,
    );
    let (axis_origin, axis_dir) = axis?;
    let angle_rad = angle_rad?;
    if angle_rad.abs() < DEGENERATE_ANGLE_RAD {
        diagnostics.push(Diagnostic::warning(format!(
            "revolve dropped: angle={} rad is degenerate \
             (|angle| must be >= 1e-12 rad)",
            angle_rad
        )));
        return Err(format!("revolve angle is degenerate: {} rad", angle_rad));
    }
    Ok(reify_ir::GeometryOp::Revolve {
        profile: profile_handle,
        axis_origin,
        axis_dir,
        angle_rad,
    })
}

#[allow(clippy::too_many_arguments)]
fn sweep_sweep(
    _kind: &reify_compiler::SweepKind,
    profiles: &[reify_compiler::GeomRef],
    step_handles: &[GeometryHandleId],
    named_steps: &HashMap<String, reify_ir::KernelHandle>,
    _args: &[(String, reify_ir::CompiledExpr)],
    _env: &OpEnv<'_>,
    _diagnostics: &mut Vec<Diagnostic>,
) -> Result<reify_ir::GeometryOp, String> {
    let profile_handle = resolve_geom_ref_impl(
        profiles
            .first()
            .ok_or_else(|| "no profile GeomRef supplied".to_string())?,
        step_handles,
        named_steps,
    )?;
    let path_handle = resolve_geom_ref_impl(
        profiles
            .get(1)
            .ok_or_else(|| "no path GeomRef supplied".to_string())?,
        step_handles,
        named_steps,
    )?;
    Ok(reify_ir::GeometryOp::Sweep {
        profile: profile_handle,
        path: path_handle,
    })
}

#[allow(clippy::too_many_arguments)]
fn sweep_extrude_symmetric(
    kind: &reify_compiler::SweepKind,
    profiles: &[reify_compiler::GeomRef],
    step_handles: &[GeometryHandleId],
    named_steps: &HashMap<String, reify_ir::KernelHandle>,
    args: &[(String, reify_ir::CompiledExpr)],
    env: &OpEnv<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<reify_ir::GeometryOp, String> {
    let profile_handle = resolve_geom_ref_impl(
        profiles
            .first()
            .ok_or_else(|| "no profile GeomRef supplied".to_string())?,
        step_handles,
        named_steps,
    )?;
    // R7 LENGTH chokepoint (task 5744, units-length γ). Before this gate a
    // bare `distance` was read as SI METRES by `Value::as_f64`, and the only
    // guard below is a degeneracy floor a 1000×-too-large value sails past.
    let distance = required_length_value(
        "distance",
        kind,
        args,
        env,
        diagnostics,
    )?;
    // RETAINED as defence-in-depth, not dead code: the near-zero arm is still
    // reachable (a finite 0 is ACCEPTED by the units gate — D1 does not
    // special-case it). Post-γ the NON-FINITE sub-condition and the `None` arm
    // are unreachable *through* `compile_geometry_op`, because
    // `accept_length_value` rejects a non-finite Length and only a numeric
    // Length reaches here; they are kept for C2's corollary — any future
    // caller that bypasses the funnel still meets a guard.
    match distance.as_f64() {
        Some(v) if v.is_finite() && v.abs() >= 2.0 * DEGENERATE_LENGTH_M => {}
        Some(v) => {
            diagnostics.push(Diagnostic::warning(format!(
                "extrude_symmetric dropped: distance={} is \
                 degenerate (|distance/2| must be finite and >= 1e-12 m \
                 per-side; i.e. |distance| >= 2e-12 m, half-distance floor)",
                v
            )));
            return Err(format!("extrude_symmetric distance is degenerate: {}", v));
        }
        None => return Err("extrude_symmetric distance is non-numeric".into()),
    }
    Ok(reify_ir::GeometryOp::ExtrudeSymmetric {
        profile: profile_handle,
        distance,
    })
}

#[allow(clippy::too_many_arguments)]
fn sweep_extrude_infinite(
    kind: &reify_compiler::SweepKind,
    profiles: &[reify_compiler::GeomRef],
    step_handles: &[GeometryHandleId],
    named_steps: &HashMap<String, reify_ir::KernelHandle>,
    args: &[(String, reify_ir::CompiledExpr)],
    env: &OpEnv<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<reify_ir::GeometryOp, String> {
    let profile_handle = resolve_geom_ref_impl(
        profiles
            .first()
            .ok_or_else(|| "no profile GeomRef supplied".to_string())?,
        step_handles,
        named_steps,
    )?;
    let axis = required_direction_arg(
        "direction",
        kind,
        args,
        env,
        diagnostics,
    )?;
    // `symmetric` is synthesized by the lowering: false for
    // `extrude_infinite`, true for `extrude_infinite_symmetric`. It is
    // required rather than defaulted, so a hand-built op that lacks it fails
    // instead of quietly building one side.
    let symmetric = eval_named_arg(
        "symmetric",
        kind,
        args,
        env,
        diagnostics,
    )
    .ok_or_else(|| format!("missing required argument 'symmetric' for {kind}"))?;
    let reify_ir::Value::Bool(both) = symmetric else {
        return Err(labelled(
            kind,
            format_args!("symmetric must be a Bool, got {}", symmetric.kind_name()),
        ));
    };
    Ok(reify_ir::GeometryOp::ExtrudeInfinite {
        profile: profile_handle,
        axis: axis.components(),
        both,
    })
}

#[allow(clippy::too_many_arguments)]
fn sweep_sweep_guided(
    _kind: &reify_compiler::SweepKind,
    profiles: &[reify_compiler::GeomRef],
    step_handles: &[GeometryHandleId],
    named_steps: &HashMap<String, reify_ir::KernelHandle>,
    _args: &[(String, reify_ir::CompiledExpr)],
    _env: &OpEnv<'_>,
    _diagnostics: &mut Vec<Diagnostic>,
) -> Result<reify_ir::GeometryOp, String> {
    let profile_handle = resolve_geom_ref_impl(
        profiles
            .first()
            .ok_or_else(|| "no profile GeomRef supplied".to_string())?,
        step_handles,
        named_steps,
    )?;
    let path_handle = resolve_geom_ref_impl(
        profiles
            .get(1)
            .ok_or_else(|| "no path GeomRef supplied".to_string())?,
        step_handles,
        named_steps,
    )?;
    let guide_handle = resolve_geom_ref_impl(
        profiles
            .get(2)
            .ok_or_else(|| "no guide GeomRef supplied".to_string())?,
        step_handles,
        named_steps,
    )?;
    Ok(reify_ir::GeometryOp::SweepGuided {
        profile: profile_handle,
        path: path_handle,
        guide: guide_handle,
    })
}

#[allow(clippy::too_many_arguments)]
fn sweep_loft_guided(
    _kind: &reify_compiler::SweepKind,
    profiles: &[reify_compiler::GeomRef],
    step_handles: &[GeometryHandleId],
    named_steps: &HashMap<String, reify_ir::KernelHandle>,
    _args: &[(String, reify_ir::CompiledExpr)],
    _env: &OpEnv<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<reify_ir::GeometryOp, String> {
    if profiles.len() < 3 {
        diagnostics.push(Diagnostic::warning(format!(
            "loft_guided dropped: expected at least 2 \
             profile refs + 1 guide ref (3 total), got {}",
            profiles.len()
        )));
        return Err(format!(
            "loft_guided requires at least 3 refs, got {}",
            profiles.len()
        ));
    }
    let guide_ref = profiles
        .last()
        .ok_or_else(|| "no guide GeomRef supplied".to_string())?;
    let profile_refs = &profiles[..profiles.len() - 1];
    let resolved_profiles: Result<Vec<GeometryHandleId>, String> = profile_refs
        .iter()
        .map(|r| resolve_geom_ref_impl(r, step_handles, named_steps))
        .collect();
    let resolved_profiles = resolved_profiles?;
    let resolved_guide = resolve_geom_ref_impl(guide_ref, step_handles, named_steps)?;
    Ok(reify_ir::GeometryOp::LoftGuided {
        profiles: resolved_profiles,
        guides: vec![resolved_guide],
    })
}

#[allow(clippy::too_many_arguments)]
fn sweep_pipe(
    kind: &reify_compiler::SweepKind,
    profiles: &[reify_compiler::GeomRef],
    step_handles: &[GeometryHandleId],
    named_steps: &HashMap<String, reify_ir::KernelHandle>,
    args: &[(String, reify_ir::CompiledExpr)],
    env: &OpEnv<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<reify_ir::GeometryOp, String> {
    let path_handle = resolve_geom_ref_impl(
        profiles
            .first()
            .ok_or_else(|| "no path GeomRef supplied".to_string())?,
        step_handles,
        named_steps,
    )?;
    // R7 LENGTH chokepoint (task 5744, units-length γ). Before this gate a
    // bare `radius` was read as SI METRES by `Value::as_f64`, and the only
    // guard below is a degeneracy floor a 1000×-too-large value sails past.
    let radius = required_length_value(
        "radius",
        kind,
        args,
        env,
        diagnostics,
    )?;
    Ok(reify_ir::GeometryOp::Pipe {
        path: path_handle,
        radius,
    })
}

// ── Static dispatch tables ────────────────────────────────────────────────────

/// Locks `$table`'s length to `$kind::VARIANT_COUNT` at compile time, so a variant
/// added to or removed from the kind enum without a matching dispatch-table row (or
/// vice versa) fails `cargo check` instead of only surfacing later as a `lookup_*`
/// miss at runtime.
macro_rules! lock_dispatch_table {
    ($table:ident, $kind:ty) => {
        const _: () = assert!(
            $table.len() == <$kind>::VARIANT_COUNT,
            concat!(
                stringify!($table),
                " / ",
                stringify!($kind),
                "::VARIANT_COUNT mismatch — a variant was added or removed without \
                 updating this production dispatch table"
            )
        );
    };
}

static SWEEP_COMPILERS: &[(reify_compiler::SweepKind, SweepCompileFn)] = &[
    (reify_compiler::SweepKind::Loft, sweep_loft),
    (reify_compiler::SweepKind::Extrude, sweep_extrude),
    (reify_compiler::SweepKind::Revolve, sweep_revolve),
    (reify_compiler::SweepKind::Sweep, sweep_sweep),
    (reify_compiler::SweepKind::ExtrudeSymmetric, sweep_extrude_symmetric),
    (reify_compiler::SweepKind::ExtrudeInfinite, sweep_extrude_infinite),
    (reify_compiler::SweepKind::SweepGuided, sweep_sweep_guided),
    (reify_compiler::SweepKind::LoftGuided, sweep_loft_guided),
    (reify_compiler::SweepKind::Pipe, sweep_pipe),
];
lock_dispatch_table!(SWEEP_COMPILERS, reify_compiler::SweepKind);

// ── Lookup helpers ────────────────────────────────────────────────────────────

fn lookup_sweep(kind: reify_compiler::SweepKind) -> Option<SweepCompileFn> {
    SWEEP_COMPILERS.iter().find(|(k, _)| *k == kind).map(|(_, f)| *f)
}

/// Resolve whether the `let` binding backing a realization was declared `aux`
/// (PRD §2.2), i.e. "no external geometric effect" → surfaced hidden.
///
/// The compiler threads `LetDecl.is_aux` directly onto `RealizationDecl.is_aux`
/// at lowering (geometry lets are lowered as realizations only — they create no
/// `ValueCellDecl`, so the flag cannot be recovered via `value_cells`). Geometry
/// params and the guarded-group path carry no source `aux` modifier and so are
/// always `false`.
///
/// Used by `tessellate_from_values` to derive `MeshSurface.default_visible`
/// on the flat (no-composition) path; the Phase-B containment walk additionally
/// ORs in any `aux` ancestor sub (T5 steps 4/6).
///
/// This is intentionally a thin wrapper over the public `RealizationDecl.is_aux`
/// field: its value is *documentary*, not behavioral. It gives the surfacing
/// call site (`surface_subtree`) a self-describing name for the visibility
/// intent and a single anchor for the non-obvious compiler-threading rationale
/// above (the field exists only because escalation esc-3903-220 added it — the
/// `aux` modifier on a geometry `let` would otherwise be dropped at lowering).
/// Keeping it avoids re-deriving that context at the use site; inlining would
/// either lose the doc or scatter it into a call-site comment.
pub(crate) fn realization_is_aux(realization: &reify_compiler::RealizationDecl) -> bool {
    realization.is_aux
}

/// Indices into `module.templates` of the *root* templates for surfacing: those
/// whose `name` is NOT the `structure_name` of any NON-collection sub anywhere
/// in the module (T5 step-4).
///
/// `CompiledModule.templates` is a flat `Vec` with no root marker, and the
/// pre-T5 evaluator surfaced *every* template standalone — so a contained child
/// appeared at un-placed local coords. The containment walk surfaces each
/// non-root descendant exactly once at its composed world pose, so only roots
/// seed the walk; contained templates are suppressed standalone.
///
/// Collection subs are deliberately excluded from the "contained" set: their
/// per-element placement is out of scope (PRD §10), so a template used *only* as
/// a `List<T>` sub still surfaces standalone as a root (unchanged behavior).
pub(crate) fn root_template_indices(module: &reify_compiler::CompiledModule) -> Vec<usize> {
    let contained: std::collections::HashSet<&str> = module
        .templates
        .iter()
        .flat_map(|t| t.sub_components.iter())
        .filter(|sub| !sub.is_collection)
        .map(|sub| sub.structure_name.as_str())
        .collect();
    module
        .templates
        .iter()
        .enumerate()
        .filter(|(_, t)| !contained.contains(t.name.as_str()))
        .map(|(idx, _)| idx)
        .collect()
}

/// Indices of every template reachable from `seeds` by following NON-collection
/// subs, inclusive of the seeds themselves (T5 amendment — cycle-loss guard).
///
/// The Phase-B driver surfaces from each root, but a template that is excluded
/// from the root set (because some sub names it) yet is reachable from NO root
/// can only sit inside a non-collection containment cycle with no acyclic entry
/// point — a self-recursive `sub child : Self`, or a mutual `A -> B -> A`. Pre-T5
/// every template surfaced standalone, so dropping such a template is a silent
/// geometry-loss regression. The driver computes `reachable_template_indices(…,
/// roots)` and surfaces any *unreached* template as a fallback root, so its
/// geometry is preserved (the per-template `surface_subtree` walk stays bounded
/// by the `depth > templates.len()` cycle guard).
///
/// `structure_name -> template index` is resolved by `position` (mirroring
/// `surface_subtree` / `root_template_indices`); collection subs are skipped to
/// match the root-set's containment definition. In an *acyclic* module every
/// non-root is reachable from some root, so this returns the full index set and
/// the fallback loop is a no-op — zero behavior change off the cyclic path.
pub(crate) fn reachable_template_indices(
    module: &reify_compiler::CompiledModule,
    seeds: &[usize],
) -> std::collections::HashSet<usize> {
    let mut reached: std::collections::HashSet<usize> = std::collections::HashSet::new();
    let mut stack: Vec<usize> = seeds.to_vec();
    while let Some(idx) = stack.pop() {
        if !reached.insert(idx) {
            continue;
        }
        for sub in &module.templates[idx].sub_components {
            if sub.is_collection {
                continue;
            }
            // Push every non-collection child; the `reached.insert` guard above
            // dedups on pop, so re-pushing an already-reached index is harmless.
            if let Some(child) = module
                .templates
                .iter()
                .position(|t| t.name == sub.structure_name)
            {
                stack.push(child);
            }
        }
    }
    reached
}

/// Pre-filter callback type for the placed-realization walk.
///
/// Called before `ApplyTransform` with `(t_idx, r_idx, entity_path)`.
/// Returns `false` to skip both the transform and visitor call for that realization.
/// Use `None` for the default "include all" behavior.
pub(crate) type PlacedPreFilter<'a> = Option<&'a dyn Fn(usize, usize, &str) -> bool>;

/// Placed-product body collected by the T7 export walk (`surface_export_bodies`).
///
/// The `entity_path` is the composed PRD §11.2 path; `handle_id` is the
/// `GeometryHandleId` of the placed body (world transform already baked in via
/// `ApplyTransform`) and `kernel` is the kernel that owns it. Handle ids are
/// kernel-local, so `handle_id` means nothing without `kernel`: resolve the
/// serving map entry with `crate::kernel_owner::resolve_owning_kernel_name`.
/// `default_visible` follows the same OR-of-aux rule as `surface_subtree`
/// (`false` iff aux or under-aux-sub).
#[derive(Debug)]
pub(crate) struct ExportBody {
    pub entity_path: String,
    pub handle_id: GeometryHandleId,
    pub kernel: KernelId,
    pub default_visible: bool,
}

/// Shared inner walk for T5 (tessellate) and T7 (export) containment-tree surfacing.
///
/// Implements the common cycle guard, placement decomposition, `ApplyTransform`
/// application, `default_visible` derivation, and `entity_path` formatting shared
/// by `surface_subtree` and `surface_export_bodies`.  The terminal action per
/// realization is delegated to `visit_realization`.
///
/// # Visitor
///
/// `visit_realization(kernel, placed, entity_path, default_visible, t_idx, r_idx, diagnostics)`
/// — called once per realization that produced a handle, after the composed world
/// transform is applied:
/// - `kernel`: mutable borrow of the kernel that OWNS the handle (over the visit call;
///   released before recursion so the sub loop can re-borrow).
/// - `placed`: the handle after `ApplyTransform` (or the source handle for
///   identity/undecomposable poses — no extra kernel op), tagged with its owning kernel.
/// - `entity_path`: PRD §11.2 composed path (owned `String`).
/// - `default_visible`: `false` iff aux or under-aux-sub (same OR rule as the callers).
/// - `t_idx`, `r_idx`: template and realization indices (for budget lookup in the
///   tessellate visitor).
/// - `diagnostics`: the walk's diagnostic accumulator; the visitor may push to it.
///
/// Callers (`surface_subtree`, `surface_export_bodies`) preserve their public signatures
/// unchanged — they are thin wrappers that capture their output collection in the closure.
#[allow(clippy::too_many_arguments)]
pub(crate) fn walk_placed_realizations<V>(
    module: &reify_compiler::CompiledModule,
    t_idx: usize,
    path_prefix: &str,
    aux_ancestor: bool,
    composed_world: &reify_ir::Value,
    depth: usize,
    terminal_handles: &[Vec<Option<KernelHandle>>],
    // task-4147: per-instance handle-row override for constructor-arg subs.
    //
    // When `Some(row)`, the realization loop reads handles from `row[r_idx]`
    // instead of `terminal_handles[t_idx][r_idx]`.  `row` is aligned with
    // `terminal_handles[t_idx]` (same length, same r_idx semantics), produced
    // by `crate::engine_build::realize_sub_override_handles` for each sub
    // with `!sub.args.is_empty()`.
    //
    // Pass `None` at roots (roots are never overridden subs) and for arg-free
    // subs (which reuse the Phase-A shared handle, no re-realization needed).
    handle_row_override: Option<&[Option<KernelHandle>]>,
    geometry_kernels: &mut BTreeMap<String, Box<dyn GeometryKernel>>,
    default_kernel_name: &str,
    env: &OpEnv<'_>,
    diagnostics: &mut Vec<Diagnostic>,
    // Optional short-circuit filter (T7 amendment, suggestion 3).
    //
    // Called BEFORE `ApplyTransform` with `(t_idx, r_idx, entity_path)`.
    // If the filter returns `false`, BOTH the transform and the visitor call are
    // skipped for that realization — no new kernel handle is minted.
    //
    // Pass `None` for the default "include all" behavior (zero overhead on the
    // tessellation hot path).  Pass `Some(f)` in `distance_between_placed` to
    // skip transforms for realizations not matching the two target paths, avoiding
    // accumulation of transient placed handles in the kernel store on repeated calls.
    pre_filter: PlacedPreFilter<'_>,
    visit_realization: &mut V,
) where
    V: FnMut(
        &mut dyn GeometryKernel,
        KernelHandle,
        String,
        bool,
        usize,
        usize,
        &mut Vec<Diagnostic>,
    ),
{
    if depth > module.templates.len() {
        return;
    }
    let template = &module.templates[t_idx];

    // Decompose the inherited world transform once for this template.
    // `Some(non-identity)` → apply via ApplyTransform before visiting;
    // identity / non-decomposable short-circuits to the source handle (no kernel op).
    let placement: Option<([f64; 4], [f64; 3])> =
        match decompose_transform_to_arrays(composed_world) {
            Some((rotation, translation))
                if rotation != [1.0, 0.0, 0.0, 0.0] || translation != [0.0, 0.0, 0.0] =>
            {
                Some((rotation, translation))
            }
            _ => None,
        };

    // task-4147: use per-instance override row when present; fall back to the
    // Phase-A shared row for arg-free subs (or at roots).
    let handles_row: &[Option<KernelHandle>] =
        handle_row_override.unwrap_or(&terminal_handles[t_idx]);

    for (r_idx, realization) in template.realizations.iter().enumerate() {
        let Some(handle) = handles_row[r_idx] else {
            continue;
        };
        // Compute entity_path BEFORE ApplyTransform so `pre_filter` can gate the
        // transform on the path (avoids minting transient handles for unwanted bodies).
        let entity_path = format!("{}#realization[{}]", path_prefix, realization.id.index);
        // Short-circuit: if the caller supplied a pre-filter and this realization is
        // not wanted, skip both the transform and the visitor — no kernel op issued.
        if pre_filter.is_some_and(|f| !f(t_idx, r_idx, &entity_path)) {
            continue;
        }
        // Task 5033 Gap D: resolve the kernel that OWNS this handle, not
        // unconditionally the default kernel.
        let resolved_kernel_name =
            resolve_owning_kernel_name(geometry_kernels, handle.kernel, default_kernel_name);
        let resolved_kernel = geometry_kernels
            .get_mut(resolved_kernel_name)
            .expect("resolved kernel must remain in the map across the surfacing walk");
        let placed_id = match placement {
            Some((rotation, translation)) => {
                match resolved_kernel.execute(&reify_ir::GeometryOp::ApplyTransform {
                    target: handle.id,
                    rotation,
                    translation,
                }) {
                    Ok(transformed) => transformed.id,
                    Err(e) => {
                        diagnostics.push(Diagnostic::error(format!(
                            "transform application error: {}",
                            e
                        )));
                        continue;
                    }
                }
            }
            None => handle.id,
        };
        let default_visible = !(aux_ancestor || realization_is_aux(realization));
        // Pass a mutable borrow of the kernel to the visitor; the borrow is
        // released when visit_realization returns, before the sub-component
        // loop re-borrows geometry_kernels for the recursive call.
        // Explicit deref-coercion: `resolved_kernel` is `&mut Box<dyn GeometryKernel>`;
        // `&mut **resolved_kernel` gives the `&mut dyn GeometryKernel` the visitor expects.
        visit_realization(
            &mut **resolved_kernel,
            KernelHandle {
                kernel: handle.kernel,
                id: placed_id,
            },
            entity_path,
            default_visible,
            t_idx,
            r_idx,
            diagnostics,
        );
    }

    // Recurse into each non-collection sub, composing the sub's `at` pose.
    for sub in &template.sub_components {
        if sub.is_collection {
            continue;
        }
        let Some(child_idx) = module
            .templates
            .iter()
            .position(|t| t.name == sub.structure_name)
        else {
            continue;
        };
        let child_prefix = format!("{}.{}", path_prefix, sub.name);
        // Geometric-relations ζ (task 4386): an `at auto` sub is placed by the
        // per-scope relate-solve, whose solved Frame the build pass wrote into
        // `values` (keyed by `auto_pose_cell`). Read it back via the auto arm;
        // every other sub evaluates its concrete `at <pose>` (or identity) as before.
        let sub_pose = if sub.auto_pose.is_some() {
            eval_auto_sub_pose(&template.name, &sub.name, env.values, diagnostics)
        } else {
            eval_sub_pose(sub.pose.as_ref(), env, diagnostics)
        };
        // Composed through `compose_pose_pair`, not `compose_pose_chain`: the
        // latter takes `&[reify_ir::Value]`, and the two-element array literal
        // needed to call it MOVES its elements — so both operands would have to
        // be cloned at this call site, on top of the clone `eval_builtin`'s
        // owned-args signature already forces inside the fold. `sub_pose` must
        // survive the call for the classifier below, and this is the per-sub
        // walk, so the borrow-taking pair form is the right one here (task 6099).
        let child_world = compose_pose_pair(composed_world, &sub_pose);
        // A failed composition collapses to `Value::Undef`, which the placement
        // decomposition below cannot distinguish from a genuine identity pose —
        // so without this the whole child subtree is SILENTLY placed at the
        // world origin. Diagnose it; deliberately do NOT `continue`, so the
        // walk's placement/surfacing shape stays byte-identical and only the
        // diagnostics vector changes (pinned by the e2e
        // `posed_subtree_still_surfaces_after_diagnostic`).
        if let Some(d) = diagnose_pose_composition_failure(
            composed_world,
            &sub_pose,
            &child_world,
            &template.name,
            &sub.name,
        ) {
            // Deduped, not pushed raw: this loop runs once per containment path
            // to `template`, so a shared template's single bad `at` clause would
            // otherwise emit one byte-identical error per instantiating parent.
            push_pose_diagnostic_deduped(diagnostics, d);
        }

        // task-4147: for constructor-arg subs, re-realize the child's handles
        // against the per-instance override value scope BEFORE the recursive
        // call (sequencing avoids overlapping `&mut geometry_kernels` borrows).
        let child_override_row: Option<Vec<Option<KernelHandle>>> = if !sub.args.is_empty() {
            Some(crate::engine_build::realize_sub_override_handles(
                &template.name,
                sub,
                &module.templates[child_idx],
                geometry_kernels,
                default_kernel_name,
                env.values,
                env.functions,
                env.meta_map,
                diagnostics,
            ))
        } else {
            None
        };

        walk_placed_realizations(
            module,
            child_idx,
            &child_prefix,
            aux_ancestor || sub.is_aux,
            &child_world,
            depth + 1,
            terminal_handles,
            child_override_row.as_deref(),
            geometry_kernels,
            default_kernel_name,
            env,
            diagnostics,
            pre_filter,
            visit_realization,
        );
    }
}

/// T7 (task 3905, robustness fix esc-3905-277): for each template, the set of
/// realization indices to **exclude** from the export walk — every
/// geometry-producing realization except the template's *final* one.
///
/// Rationale: a boolean (or modify / sweep / …) whose operands are bound to named
/// lets — e.g. `let a = box(...); let b = box(...); let r = union(a, b)` — compiles
/// to one realization per let, BUT the compiler *inlines* each operand's
/// construction into the consuming realization (`r`'s ops are `[Box, Box,
/// Boolean(Step0, Step1)]`, referencing its operands by intra-realization
/// `GeomRef::Step`, not by cross-realization `GeomRef::Sub`). The `a`/`b`
/// realizations are therefore standalone duplicates of geometry already contained
/// in `r`. Surfacing all three (the pre-fix behavior, filtered only by `aux`)
/// shipped a STEP file with the two consumed input boxes PLUS their union — three
/// overlapping solids.
///
/// The pre-T7 export took `*step_handles.last()` — the terminal handle of the LAST
/// geometry-producing realization in declaration order, i.e. the un-consumed
/// result. This restores that "final realization per template" semantics while
/// preserving T7's multi-body-via-sub-components behavior: each *sub-component* is a
/// distinct template surfaced by the containment walk, so two product subs still
/// yield two bodies — only redundant *intra-template* intermediate lets are pruned.
///
/// `final` is the highest `r_idx` for which `terminal_handles[t][r]` is `Some`
/// (matching `step_handles.last()`); realizations that produced no handle are
/// already skipped by the walk, so including them in the skip set is harmless.
pub(crate) fn non_final_realization_indices(
    module: &reify_compiler::CompiledModule,
    terminal_handles: &[Vec<Option<KernelHandle>>],
) -> Vec<HashSet<usize>> {
    module
        .templates
        .iter()
        .enumerate()
        .map(|(t_idx, template)| {
            // Index of the final geometry-producing realization (highest r_idx
            // with a recorded terminal handle) — equals `step_handles.last()`.
            //
            // task 5345: a query-only realization (a hoisted `__geoq_<N>`
            // inline geometry-query argument) is measurement scaffolding, not a
            // body, so it is INELIGIBLE to be the final realization. Without
            // this, `let body = box(..)  let v = volume(torus(..))` would give
            // `body`->r0 and `__geoq_0`->r1, and the user's real box would be
            // silently dropped from STEP/STL/3MF in favour of the torus.
            let final_idx = terminal_handles.get(t_idx).and_then(|handles| {
                handles.iter().enumerate().rev().find_map(|(r_idx, h)| {
                    let query_only = template
                        .realizations
                        .get(r_idx)
                        .is_some_and(|r| r.is_query_only);
                    (h.is_some() && !query_only).then_some(r_idx)
                })
            });
            // Skip every realization that is not the final one — and every
            // query-only realization unconditionally (it is never `final_idx`
            // by the guard above, so this is belt-and-braces documentation of
            // intent rather than an extra exclusion).
            (0..template.realizations.len())
                .filter(|r_idx| {
                    Some(*r_idx) != final_idx
                        || template.realizations[*r_idx].is_query_only
                })
                .collect()
        })
        .collect()
}

/// T7 export walk (task 3905): collect placed product bodies for Phase-B export.
///
/// Thin wrapper over `walk_placed_realizations` that pushes each placed realization
/// as an `ExportBody` tagged with the kernel that owns it (handle_id + kernel +
/// entity_path + default_visible) without tessellating.
///
/// `skip` (indexed by `t_idx`) lists realization indices to exclude — every
/// non-final intra-template realization (see [`non_final_realization_indices`]) —
/// so only the un-consumed final product body of each template is exported.
///
/// The `default_visible` flag uses the same OR-of-aux derivation as `surface_subtree` —
/// `default_visible == false` ⟺ aux or under-aux-sub ⟺ excluded from export by the
/// caller.  Source handles remain valid after `ApplyTransform` (T3 non-destructive).
/// Identity/undecomposable world transforms short-circuit to the source handle (no kernel op).
///
/// Cycle guard: same `depth > module.templates.len()` bound as `walk_placed_realizations`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn surface_export_bodies(
    module: &reify_compiler::CompiledModule,
    t_idx: usize,
    path_prefix: &str,
    // True when any ancestor sub was declared `aux` (inherited down the walk).
    aux_ancestor: bool,
    // Composed world transform inherited from root, accrued down the walk.
    composed_world: &reify_ir::Value,
    depth: usize,
    terminal_handles: &[Vec<Option<KernelHandle>>],
    geometry_kernels: &mut BTreeMap<String, Box<dyn GeometryKernel>>,
    default_kernel_name: &str,
    env: &OpEnv<'_>,
    // T7 robustness fix (esc-3905-277): per-template non-final realization
    // indices. A realization at (t, r) with `skip[t].contains(&r)` is a redundant
    // intra-template intermediate let (its geometry is inlined into the template's
    // final realization) and is excluded from export.
    skip: &[HashSet<usize>],
    // Optional entity-path pre-filter (T7 amendment, suggestion 3).
    // Passed through to `walk_placed_realizations`; checked BEFORE `ApplyTransform`.
    // `None` = include all non-skipped bodies (default for `build()`).
    // `Some(f)` = also skip bodies whose path doesn't satisfy `f` (used by
    // `distance_between_placed` to avoid minting transient handles for non-target paths).
    pre_filter: PlacedPreFilter<'_>,
    export_bodies: &mut Vec<ExportBody>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    // Combine the caller-supplied path pre-filter (gates ApplyTransform before calling
    // the walk) with the intra-template skip set (excludes boolean operand lets).
    // The combined closure is used as the walk's pre_filter so that BOTH checks happen
    // BEFORE the kernel operation is issued, saving a transient handle per skipped body.
    let combined_filter: &dyn Fn(usize, usize, &str) -> bool = &|t: usize, r: usize, path: &str| {
        !skip.get(t).is_some_and(|set| set.contains(&r)) && pre_filter.is_none_or(|f| f(t, r, path))
    };
    walk_placed_realizations(
        module,
        t_idx,
        path_prefix,
        aux_ancestor,
        composed_world,
        depth,
        terminal_handles,
        None, // handle_row_override: roots are never overridden subs
        geometry_kernels,
        default_kernel_name,
        env,
        diagnostics,
        Some(combined_filter),
        &mut |_kernel, placed, entity_path, default_visible, _t, _r, _diag| {
            // The combined pre_filter already excluded non-final / non-target
            // realizations before the transform, so every body reaching this
            // visitor should be collected unconditionally.
            export_bodies.push(ExportBody {
                entity_path,
                handle_id: placed.id,
                kernel: placed.kernel,
                default_visible,
            });
        },
    );
}

/// Phase-B containment-tree surfacing (T5 steps 4/6/10).
///
/// Thin wrapper over `walk_placed_realizations` that tessellates each placed
/// realization into a `MeshSurface`.
///
/// Depth-first walk from a root template: surface the current template's
/// realizations under `path_prefix` (the dotted entity-path prefix that precedes
/// the `#realization[i]` suffix), then recurse into each NON-collection sub with
/// `path_prefix` extended by `.<sub-name>`. The realization's terminal handle is
/// looked up positionally from `terminal_handles[t_idx][r_idx]` (recorded by
/// Phase A); `None` (no geometry produced) is skipped. The default kernel is
/// re-borrowed by name to tessellate, mirroring the pre-T5 terminal-handle path.
///
/// Entity-path scheme (PRD §11.2 `parent.sub#realization[i]`): for a ROOT,
/// `path_prefix` is the template name, so the surface path equals
/// `realization.id.to_string()` (`<entity>#realization[<index>]`) — bit-identical
/// to pre-T5. For a DESCENDANT, `path_prefix` is `<root>.<sub>…`, giving e.g.
/// `Assembly.c#realization[0]`.
///
/// `depth` bounds the recursion: a simple path in an acyclic sub-graph visits at
/// most `templates.len()` distinct templates, so a depth past that implies a
/// non-collection sub cycle (e.g. a recursive structure reached via a root). We
/// stop there to avoid unbounded recursion — runtime recursion unfolding is a
/// separate concern (`unfold.rs`) and out of this surfacing path's scope.
///
/// step-10 composes each sub's `at` pose down the walk (`eval_sub_pose` +
/// `compose_pose_chain`) and applies the resulting world transform via
/// `GeometryOp::ApplyTransform` on the default kernel before tessellation;
/// identity / un-placed poses short-circuit and tessellate the handle directly.
/// Step-6 threads `aux` inheritance.
#[allow(clippy::too_many_arguments)]
pub(crate) fn surface_subtree(
    module: &reify_compiler::CompiledModule,
    t_idx: usize,
    path_prefix: &str,
    // True when any ancestor sub on the path to this template was declared
    // `aux` (PRD §3 rule 2: an aux sub means the whole contained subtree has no
    // external geometric effect). Inherited down the walk; ORed with each
    // realization's own `aux` to derive `default_visible`. `false` at roots.
    aux_ancestor: bool,
    // T5 step-10: the composed world transform inherited from the root down to
    // this template (`pose_root ∘ … ∘ pose_parent`). Identity at roots. When
    // non-identity, applied to each realization's terminal geometry (via
    // `GeometryOp::ApplyTransform` on the default kernel) before tessellation so
    // the descendant surfaces at its composed world pose.
    composed_world: &reify_ir::Value,
    depth: usize,
    terminal_handles: &[Vec<Option<KernelHandle>>],
    // `&mut` so a non-identity `composed_world` can `execute` an ApplyTransform
    // on the default kernel before tessellating; the pre-step-10 walk only read
    // the kernel to tessellate.
    geometry_kernels: &mut BTreeMap<String, Box<dyn GeometryKernel>>,
    default_kernel_name: &str,
    tessellation_budgets: &[Vec<f64>],
    // T5 step-10: parent value / function / meta context for evaluating each
    // sub's `at` pose via `eval_sub_pose`.
    env: &OpEnv<'_>,
    meshes: &mut Vec<crate::MeshSurface>,
    diagnostics: &mut Vec<Diagnostic>,
    // Determinacy β (task 4198): when `true`, call
    // `kernel.measure_mesh_deviation` for each successfully tessellated
    // occurrence and insert the result into `achieved_repr_tol`. `false`
    // by default — zero overhead when γ assertions are not active.
    capture_repr_tol: bool,
    // Determinacy β (task 4198): per-build map from realized-occurrence name
    // ("{entity}#realization[{index}]") to sampled max facet-chord deviation
    // in SI metres. Populated here (the unique site holding kernel + placed handle
    // + fresh mesh + entity_path simultaneously) when `capture_repr_tol` is
    // true. Recording is skip-on-None and skip-on-empty-mesh so the map never
    // contains misleading 0.0 entries (honest absence = missing key, B3).
    achieved_repr_tol: &mut BTreeMap<String, f64>,
) {
    // Tessellation surfaces all *bodies*, so there is no path filter — but a
    // query-only realization (task 5345: a hoisted `__geoq_<N>` inline
    // geometry-query argument) is not a body at all. Without this gate the
    // viewer/mesh list would show a phantom solid the user never declared,
    // while the export walk correctly omits it (`non_final_realization_indices`)
    // — the two lists must agree.
    let not_query_only = |t: usize, r: usize, _path: &str| {
        !module
            .templates
            .get(t)
            .and_then(|tpl| tpl.realizations.get(r))
            .is_some_and(|real| real.is_query_only)
    };
    walk_placed_realizations(
        module,
        t_idx,
        path_prefix,
        aux_ancestor,
        composed_world,
        depth,
        terminal_handles,
        None, // handle_row_override: roots are never overridden subs
        geometry_kernels,
        default_kernel_name,
        env,
        diagnostics,
        Some(&not_query_only),
        &mut |kernel, placed, entity_path, default_visible, t, r, diag| {
            let budget = tessellation_budgets[t][r];
            match kernel.tessellate(placed.id, budget) {
                Ok(mesh) => {
                    // Determinacy β (task 4198): record the sampled max
                    // facet-chord deviation BEFORE moving entity_path into
                    // MeshSurface. Gated on `capture_repr_tol` so the hot
                    // path pays zero overhead (no BRepExtrema projection,
                    // no actor round-trip) when γ assertions are not active.
                    // Only record for non-empty meshes — an empty mesh yields
                    // honest absence (missing key), never 0.0.
                    // measure_mesh_deviation returns None for non-OCCT kernels
                    // (default-absent trait method, B3). Anti-circularity: the
                    // metric takes no tolerance argument and measures actual
                    // facet-chord error, NOT the configured deflection budget.
                    if capture_repr_tol
                        && !mesh.indices.is_empty()
                        && let Some(dev) = kernel.measure_mesh_deviation(placed.id, &mesh)
                    {
                        achieved_repr_tol.insert(entity_path.clone(), dev);
                    }
                    // step-6: hide iff any `aux` ancestor sub OR this realization's
                    // own `aux` let. aux bodies are still tessellated and shipped —
                    // only hidden by default.
                    meshes.push(crate::MeshSurface {
                        entity_path,
                        mesh,
                        default_visible,
                        // `t` is the owning template of this realization (the
                        // same index `tessellation_budgets[t][r]` reads), so a
                        // composed descendant names its declaring template.
                        template: module.templates[t].name.clone(),
                    });
                }
                Err(e) => {
                    diag.push(Diagnostic::error(format!("tessellation error: {}", e)));
                }
            }
        },
    );
}

#[cfg(test)]
mod test_support;

#[cfg(test)]
mod tests;

#[cfg(test)]
mod flat_map_tests;
