//! The curve family: `line_segment`, `arc`, `helix`, `interp_curve`,
//! `bezier_curve` and `nurbs_curve`, each compiled by a `curve_*` fn that
//! [`compile_curve`]'s exhaustive match over `CurveKind` dispatches to.

use reify_core::Diagnostic;

use crate::op_env::OpEnv;
use crate::geometry_ops::args::named::{
    CoordName, DEGENERATE_LENGTH_M, accept_variadic_length_args, decode_axis,
    eval_all_args_to_values, required_angle_args, required_direction_arg, required_length_arg,
    required_length_args, required_length_point3_arg, required_resolved_arg,
};

fn curve_line_segment(
    kind: &reify_compiler::CurveKind,
    args: &[(String, reify_ir::CompiledExpr)],
    env: &OpEnv<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<reify_ir::GeometryOp, String> {
    // The Axis form, `line_segment(axis, start, end)`, told apart by the
    // presence of `axis` as in sweep_revolve: the segment of the datum between
    // two signed distances along it. Every argument is read before the first
    // `?`, so a bare start/end still reports when the axis fails too.
    if args.iter().any(|(n, _)| n == "axis") {
        let axis = required_resolved_arg("axis", kind, args, env, diagnostics)
            .and_then(|axis| decode_axis(&axis, kind, diagnostics));
        let distances = required_length_args(["start", "end"], kind, args, env, diagnostics);
        let (origin, dir) = axis?;
        let [start, end] = distances?;
        if (end - start).abs() < DEGENERATE_LENGTH_M {
            return Err(format!(
                "line_segment is a zero-length segment: start ({start} m) and end ({end} m) \
                 coincide"
            ));
        }
        let [x1, y1, z1] = [0, 1, 2].map(|i| origin[i] + start * dir[i]);
        let [x2, y2, z2] = [0, 1, 2].map(|i| origin[i] + end * dir[i]);
        return Ok(reify_ir::GeometryOp::LineSegment {
            x1,
            y1,
            z1,
            x2,
            y2,
            z2,
        });
    }
    // BOTH endpoints are points in space, so all six components are gated
    // (task 5623's R1 sweep). `line_segment` has no dimensionless neighbour —
    // no direction vector, no count, no angle — so no `f64_arg` closure
    // survives to contend for the `&mut diagnostics` borrow.
    //
    // ONE call, not one per endpoint: `required_length_args` only guarantees
    // all-failures-at-once WITHIN a call, and a fully bare
    // `line_segment(0, 0, 0, 10, 0, 0)` is exactly the case that would
    // otherwise need one rebuild per component.
    let [x1, y1, z1, x2, y2, z2] = required_length_args(
        ["x1", "y1", "z1", "x2", "y2", "z2"],
        kind,
        args,
        env,
        diagnostics,
    )?;
    Ok(reify_ir::GeometryOp::LineSegment {
        x1,
        y1,
        z1,
        x2,
        y2,
        z2,
    })
}

fn curve_arc(
    kind: &reify_compiler::CurveKind,
    args: &[(String, reify_ir::CompiledExpr)],
    env: &OpEnv<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<reify_ir::GeometryOp, String> {
    // Every argument is read before any `?`, so a bare centre, a bare radius
    // and a bare angle are all reported in one build.
    let center = required_length_point3_arg(
        "center",
        ["center.x", "center.y", "center.z"],
        kind,
        args,
        env,
        diagnostics,
    );
    let radius = required_length_arg(
        "radius",
        kind,
        args,
        env,
        diagnostics,
    );
    let angles = required_angle_args(
        ["start_angle", "end_angle"],
        kind,
        args,
        env,
        diagnostics,
    );
    let normal = required_direction_arg(
        "normal",
        kind,
        args,
        env,
        diagnostics,
    )
    .map(|unit| unit.components());
    let center = center?;
    let radius = radius?.metres();
    let [start_angle, end_angle] = angles?;
    Ok(reify_ir::GeometryOp::Arc {
        center,
        radius,
        start_angle,
        end_angle,
        axis: normal?,
    })
}

fn curve_helix(
    kind: &reify_compiler::CurveKind,
    args: &[(String, reify_ir::CompiledExpr)],
    env: &OpEnv<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<reify_ir::GeometryOp, String> {
    // All three are lengths — a radius, a rise-per-turn, and a height — so all
    // three are gated (task 5623's R1 sweep) and, as in `curve_line_segment`,
    // no `f64_arg` closure survives. `pitch` is a LENGTH per turn, not an
    // angle: the turn count is implied by `height / pitch`. Read as ONE group
    // so a bare `helix(10, 2, 40)` reports all three names in a single build.
    let [radius, pitch, height] = required_length_args(
        ["radius", "pitch", "height"],
        kind,
        args,
        env,
        diagnostics,
    )?;
    Ok(reify_ir::GeometryOp::Helix {
        radius,
        pitch,
        height,
    })
}

fn curve_interp_curve(
    _kind: &reify_compiler::CurveKind,
    args: &[(String, reify_ir::CompiledExpr)],
    env: &OpEnv<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<reify_ir::GeometryOp, String> {
    // EVERY position is a coordinate of a point in space, so every position is
    // gated (task 5658's R2 sweep). `interp` is arity-open and has no
    // dimensionless neighbour at all — no direction vector, no count, no angle
    // — so the gate closure is unconditional.
    //
    // The literal `"interp"` label, not `CurveKind`'s `Display` (which renders
    // `interp_curve`): the diagnostic must name the builtin the author wrote.
    let vals = eval_all_args_to_values(args, env);
    let coords = accept_variadic_length_args(
        "interp",
        args,
        &vals,
        &|i| Some(CoordName::xyz(i)),
        diagnostics,
    )?;
    let points: Vec<[f64; 3]> =
        coords.chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect();
    Ok(reify_ir::GeometryOp::InterpCurve { points })
}

fn curve_bezier_curve(
    _kind: &reify_compiler::CurveKind,
    args: &[(String, reify_ir::CompiledExpr)],
    env: &OpEnv<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<reify_ir::GeometryOp, String> {
    // EVERY position is a coordinate of a control point, so every position is
    // gated (task 5658's R2 sweep). Like `interp` and `line_segment`, `bezier`
    // has no dimensionless neighbour — no direction vector, no count, no angle
    // — so the gate closure is unconditional.
    let vals = eval_all_args_to_values(args, env);
    let coords = accept_variadic_length_args(
        "bezier",
        args,
        &vals,
        &|i| Some(CoordName::xyz(i)),
        diagnostics,
    )?;
    let control_points: Vec<[f64; 3]> =
        coords.chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect();
    Ok(reify_ir::GeometryOp::BezierCurve { control_points })
}

fn curve_nurbs_curve(
    _kind: &reify_compiler::CurveKind,
    args: &[(String, reify_ir::CompiledExpr)],
    env: &OpEnv<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<reify_ir::GeometryOp, String> {
    // TWO-PHASE, and the phasing is load-bearing (task 5658's R2 sweep).
    //
    // Per-arg triage — written down so task 5752's closure guard can lift it:
    //
    //   0 `degree`   — a polynomial degree, i.e. a count  → dimensionless
    //   1 `n_points` — a count                            → dimensionless
    //   `2 .. 2+3n`  — coordinates of control points      → **LENGTH**, gated
    //   `2+3n..2+4n` — weights, rational blending factors → dimensionless
    //   `2+4n ..`    — knots, parameter-space values      → dimensionless
    //
    // Note for 5752: the gated span is ARITY-DEPENDENT (it is a function of
    // `n_points`, itself an argument), so an allowlist that probes arities
    // 0..=14 needs its keys per-arity — `2..8` is right only at n_points=2.
    //
    // WHY the phases: the span cannot be known before evaluation, so units
    // cannot be checked first. Running structural validation first is also what
    // keeps the ARITY diagnostics ahead of the units ones — otherwise an author
    // whose nurbs is too short would be told to dimension a coordinate the
    // curve does not have enough arguments to have.
    //
    // TWO accepted behaviour changes, both on the non-finite WEIGHT / KNOT
    // path, both verified not to move any existing assertion:
    //
    //   ORDER — a non-finite weight or knot is now reported AFTER the
    //   degree/n_points/arity checks rather than before (same wording, same
    //   drop, later position in the order). Only `degree` and `n_points` keep
    //   their pre-checks ahead of the structural gates, because those two gates
    //   read them.
    //
    //   MULTIPLICITY — EVERY non-finite weight and knot is now reported in one
    //   build, not just the first. The pre-5658 reader (`eval_all_args_to_f64`,
    //   deleted in 5661 once `profile_polygon` became its last caller)
    //   short-circuited at the first `None` via `collect::<Option<_>>()`;
    //   `accept_variadic_length_args` loops to completion, so a nurbs with two
    //   NaN knots emits two warnings where it previously emitted one. That is
    //   the same all-at-once policy the gated positions follow, extended to the
    //   un-gated ones for free.
    //
    // Both are pinned in `geometry_ops/tests.rs`, by
    // `compile_geometry_op_nurbs_non_finite_weight_and_knot_drop_the_op` and
    // `compile_geometry_op_nurbs_reports_every_non_finite_knot_in_one_build`.
    let vals = eval_all_args_to_values(args, env);

    // ── Phase 1: STRUCTURE ────────────────────────────────────────────────
    // Bare read of degree/n_points only — today's read, today's wording,
    // today's `Err`.
    let mut head = [0.0_f64; 2];
    for (i, slot) in head.iter_mut().enumerate().take(vals.len()) {
        match vals[i].as_f64() {
            Some(f) if f.is_finite() => *slot = f,
            _ => {
                let name = args.get(i).map_or("?", |(n, _)| n.as_str());
                diagnostics.push(Diagnostic::warning(format!(
                    "nurbs arg '{}' is non-finite",
                    name
                )));
                return Err("failed to evaluate all nurbs args to f64".to_string());
            }
        }
    }
    if vals.len() < 2 {
        diagnostics.push(Diagnostic::error(
            "nurbs() requires at least degree and n_points arguments".to_string(),
        ));
        return Err("nurbs() requires at least degree and n_points".into());
    }
    if head[0] < 1.0 || head[0] != head[0].trunc() || head[0] > 25.0 {
        diagnostics.push(Diagnostic::error(format!(
            "nurbs() degree must be a positive integer (1..25), got {}",
            head[0]
        )));
        return Err(format!("nurbs() degree invalid: {}", head[0]));
    }
    let degree = head[0] as usize;
    if head[1] < 2.0 || head[1] != head[1].trunc() || head[1] > (vals.len() as f64)
    {
        diagnostics.push(Diagnostic::error(
            format!(
                "nurbs() n_points must be a positive integer >= 2 and consistent with argument count, got {}",
                head[1]
            ),
        ));
        return Err(format!("nurbs() n_points invalid: {}", head[1]));
    }
    let n_points = head[1] as usize;
    let expected_min = 2 + n_points * 3 + n_points;
    if vals.len() < expected_min {
        diagnostics.push(Diagnostic::error(format!(
            "nurbs() got fewer arguments than expected for {} control points",
            n_points,
        )));
        return Err(format!(
            "nurbs() too few arguments for {} control points",
            n_points
        ));
    }
    // ── Phase 2: UNITS ────────────────────────────────────────────────────
    // Only the pole span is gated; every other position keeps the bare
    // `as_f64` + finiteness read the helper already performs, so the weights
    // and knots behave exactly as before. `i - pole_start` renumbers from the
    // span, so the first control point's x reads `x1` rather than `x2`.
    let pole_start = 2;
    let pole_end = pole_start + n_points * 3;
    let vals = accept_variadic_length_args(
        "nurbs",
        args,
        &vals,
        &|i| {
            (pole_start..pole_end)
                .contains(&i)
                .then(|| CoordName::xyz(i - pole_start))
        },
        diagnostics,
    )?;

    let weight_end = pole_end + n_points;
    let control_points: Vec<[f64; 3]> = vals[pole_start..pole_end]
        .chunks_exact(3)
        .map(|c| [c[0], c[1], c[2]])
        .collect();
    let weights: Vec<f64> = vals[pole_end..weight_end].to_vec();
    let knots: Vec<f64> = vals[weight_end..].to_vec();
    if knots.is_empty() {
        diagnostics.push(Diagnostic::error(
            "nurbs() requires at least 1 knot value".to_string(),
        ));
        return Err("nurbs() requires at least 1 knot value".into());
    }
    let expected_knots = n_points + degree + 1;
    if knots.len() != expected_knots {
        diagnostics.push(Diagnostic::error(format!(
            "nurbs() expected {} knots (n_points + degree + 1 = {} + {} + 1), got {}",
            expected_knots, n_points, degree, knots.len(),
        )));
        return Err(format!(
            "nurbs() wrong knot count: expected {}, got {}",
            expected_knots,
            knots.len()
        ));
    }
    Ok(reify_ir::GeometryOp::NurbsCurve {
        control_points,
        weights,
        knots,
        degree,
    })
}

/// Compile a curve op: one exhaustive match over `CurveKind` (no `_` arm), so a new
/// variant is a compile error here until it is routed to its compile fn.
/// A catch-all arm fails clippy: `wildcard_enum_match_arm` catches one standing in for two
/// or more variants, and `match_wildcard_for_single_variants` catches one standing in for one.
#[deny(
    clippy::wildcard_enum_match_arm,
    clippy::match_wildcard_for_single_variants
)]
pub(super) fn compile_curve(
    kind: &reify_compiler::CurveKind,
    args: &[(String, reify_ir::CompiledExpr)],
    env: &OpEnv<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<reify_ir::GeometryOp, String> {
    use reify_compiler::CurveKind;
    match kind {
        CurveKind::LineSegment => curve_line_segment(kind, args, env, diagnostics),
        CurveKind::Arc => curve_arc(kind, args, env, diagnostics),
        CurveKind::Helix => curve_helix(kind, args, env, diagnostics),
        CurveKind::InterpCurve => curve_interp_curve(kind, args, env, diagnostics),
        CurveKind::BezierCurve => curve_bezier_curve(kind, args, env, diagnostics),
        CurveKind::NurbsCurve => curve_nurbs_curve(kind, args, env, diagnostics),
    }
}
