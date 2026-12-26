//! The sweep family: `loft`, `extrude`, `revolve`, `sweep`,
//! `extrude_symmetric`, `extrude_infinite`, `sweep_guided`, `loft_guided` and
//! `pipe`, each compiled by a `sweep_*` fn that [`compile_sweep`]'s exhaustive
//! match over `SweepKind` dispatches to.

use std::collections::HashMap;

use reify_core::Diagnostic;
use reify_ir::GeometryHandleId;

use crate::op_env::OpEnv;
use crate::geometry_ops::args::named::{
    DEGENERATE_ANGLE_RAD, DEGENERATE_LENGTH_M, decode_axis, eval_named_arg, labelled,
    required_angle_arg, required_direction_arg, required_length_point3_arg, required_length_value,
    required_resolved_arg,
};

use super::geom_ref::resolve_geom_ref_impl;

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

/// Compile a sweep op: one exhaustive match over `SweepKind` (no `_` arm), so a new
/// variant is a compile error here until it is routed to its compile fn.
#[allow(clippy::too_many_arguments)]
pub(super) fn compile_sweep(
    kind: &reify_compiler::SweepKind,
    profiles: &[reify_compiler::GeomRef],
    step_handles: &[GeometryHandleId],
    named_steps: &HashMap<String, reify_ir::KernelHandle>,
    args: &[(String, reify_ir::CompiledExpr)],
    env: &OpEnv<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<reify_ir::GeometryOp, String> {
    use reify_compiler::SweepKind;
    match kind {
        SweepKind::Loft => sweep_loft(
            kind,
            profiles,
            step_handles,
            named_steps,
            args,
            env,
            diagnostics,
        ),
        SweepKind::Extrude => sweep_extrude(
            kind,
            profiles,
            step_handles,
            named_steps,
            args,
            env,
            diagnostics,
        ),
        SweepKind::Revolve => sweep_revolve(
            kind,
            profiles,
            step_handles,
            named_steps,
            args,
            env,
            diagnostics,
        ),
        SweepKind::Sweep => sweep_sweep(
            kind,
            profiles,
            step_handles,
            named_steps,
            args,
            env,
            diagnostics,
        ),
        SweepKind::ExtrudeSymmetric => sweep_extrude_symmetric(
            kind,
            profiles,
            step_handles,
            named_steps,
            args,
            env,
            diagnostics,
        ),
        SweepKind::ExtrudeInfinite => sweep_extrude_infinite(
            kind,
            profiles,
            step_handles,
            named_steps,
            args,
            env,
            diagnostics,
        ),
        SweepKind::SweepGuided => sweep_sweep_guided(
            kind,
            profiles,
            step_handles,
            named_steps,
            args,
            env,
            diagnostics,
        ),
        SweepKind::LoftGuided => sweep_loft_guided(
            kind,
            profiles,
            step_handles,
            named_steps,
            args,
            env,
            diagnostics,
        ),
        SweepKind::Pipe => sweep_pipe(
            kind,
            profiles,
            step_handles,
            named_steps,
            args,
            env,
            diagnostics,
        ),
    }
}
