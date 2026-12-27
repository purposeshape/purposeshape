//! The pattern family: `linear_pattern`, `circular_pattern`, `mirror`,
//! `linear_pattern_2d` and `arbitrary_pattern`, each compiled by a `pattern_*`
//! fn that [`compile_pattern`]'s exhaustive match over `PatternKind` dispatches to.

use reify_core::Diagnostic;
use reify_ir::GeometryHandleId;

use crate::op_env::OpEnv;
use crate::geometry_ops::pose::accept_transform_to_arrays;
use crate::geometry_ops::args::named::{
    decode_axis, decode_plane, eval_named_arg, required_angle_value, required_dimensionless_arg,
    required_direction_arg, required_length_args, required_length_point3_arg, required_length_value,
    required_resolved_arg,
};

/// Validate and convert a pattern count from f64 to usize.
///
/// Rejects non-positive values, non-integers, and values exceeding
/// a reasonable upper bound. Returns `Err` with a diagnostic when
/// the count is invalid.
fn validate_pattern_count(
    raw: f64,
    arg_name: &str,
    kind_label: impl std::fmt::Display,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<usize, String> {
    if raw < 1.0 {
        diagnostics.push(Diagnostic::warning(format!(
            "pattern {} dropped: {}={} is less than 1 (must be a positive integer)",
            kind_label, arg_name, raw
        )));
        return Err("invalid pattern count: less than 1".to_string());
    }
    if raw != raw.floor() {
        diagnostics.push(Diagnostic::warning(format!(
            "pattern {} dropped: {}={} is not an integer",
            kind_label, arg_name, raw
        )));
        return Err("invalid pattern count: not an integer".to_string());
    }
    if raw > 100_000.0 {
        diagnostics.push(Diagnostic::warning(format!(
            "pattern {} dropped: {}={} exceeds upper bound of 100000",
            kind_label, arg_name, raw
        )));
        return Err("invalid pattern count: exceeds upper bound".to_string());
    }
    Ok(raw as usize)
}

/// Read a REQUIRED pattern-count named argument (`count`, `count1`, `count2`)
/// through [`required_dimensionless_arg`] and validate it through
/// [`validate_pattern_count`].
fn required_pattern_count(
    name: &str,
    kind_label: impl std::fmt::Display + Copy,
    args: &[(String, reify_ir::CompiledExpr)],
    env: &OpEnv<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<usize, String> {
    let raw = required_dimensionless_arg(name, kind_label, args, env, diagnostics)?;
    validate_pattern_count(raw, name, kind_label, diagnostics)
}

fn pattern_linear(
    kind: &reify_compiler::PatternKind,
    target_id: GeometryHandleId,
    args: &[(String, reify_ir::CompiledExpr)],
    env: &OpEnv<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<reify_ir::GeometryOp, String> {
    // Every argument is read before any `?`, so a bad direction, a bad count
    // and a bare spacing are all reported in one build.
    let direction = required_direction_arg(
        "direction",
        kind,
        args,
        env,
        diagnostics,
    )
    .map(|unit| unit.components());
    let count = required_pattern_count(
        "count",
        kind,
        args,
        env,
        diagnostics,
    );
    // LENGTH-required: reject a bare/dimensionless spacing (op dropped) rather
    // than silently reading it as SI metres; re-wrap as a LENGTH Scalar so the
    // IR/kernel spacing representation is unchanged.
    let spacing = required_length_value(
        "spacing",
        kind,
        args,
        env,
        diagnostics,
    );
    Ok(reify_ir::GeometryOp::LinearPattern {
        target: target_id,
        direction: direction?,
        count: count?,
        spacing: spacing?,
    })
}

fn pattern_circular(
    kind: &reify_compiler::PatternKind,
    target_id: GeometryHandleId,
    args: &[(String, reify_ir::CompiledExpr)],
    env: &OpEnv<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<reify_ir::GeometryOp, String> {
    // Every argument is read before any `?`, so a bad axis, a bad count and a
    // bare angle are all reported in one build.
    let axis = required_resolved_arg("axis", kind, args, env, diagnostics)
        .and_then(|axis_val| decode_axis(&axis_val, kind, diagnostics));
    let count = required_pattern_count(
        "count",
        kind,
        args,
        env,
        diagnostics,
    );
    // TASK #1763 REVERSED HERE: a bare `circular_pattern` angle no longer
    // means DEGREES, and the shared resolver that converted it (with a
    // code-less deprecation Warning) is gone. #1763 was decided
    // per-builtin; the case for settling it across the whole surface
    // instead is docs/prds/v0_6/angle-units-surface-convergence.md §3.10.
    // Do not re-derive #1763 from this one call site and restore it.
    let angle = required_angle_value(
        "angle",
        kind,
        args,
        env,
        diagnostics,
    );
    let (axis_origin, axis_dir) = axis?;
    Ok(reify_ir::GeometryOp::CircularPattern {
        target: target_id,
        axis_origin,
        axis_dir,
        count: count?,
        angle: angle?,
    })
}

fn pattern_mirror(
    kind: &reify_compiler::PatternKind,
    target_id: GeometryHandleId,
    args: &[(String, reify_ir::CompiledExpr)],
    env: &OpEnv<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<reify_ir::GeometryOp, String> {
    if args.iter().any(|(n, _)| n == "plane") {
        let plane_val = eval_named_arg(
            "plane",
            kind,
            args,
            env,
            diagnostics,
        )
        .ok_or_else(|| format!("missing required argument 'plane' for {}", kind))?;
        let (plane_origin, plane_normal) = decode_plane(&plane_val, kind, diagnostics)?;
        Ok(reify_ir::GeometryOp::Mirror {
            target: target_id,
            plane_origin,
            plane_normal,
        })
    } else {
        // Both are read before either `?`, so each pushes its own diagnostic,
        // if it has one, in one build; the origin's Err is the one returned.
        let plane_origin = required_length_point3_arg(
            "origin",
            ["origin.x", "origin.y", "origin.z"],
            kind,
            args,
            env,
            diagnostics,
        );
        let plane_normal = required_direction_arg(
            "normal",
            kind,
            args,
            env,
            diagnostics,
        )
        .map(|unit| unit.components());
        Ok(reify_ir::GeometryOp::Mirror {
            target: target_id,
            plane_origin: plane_origin?,
            plane_normal: plane_normal?,
        })
    }
}

fn pattern_linear2d(
    kind: &reify_compiler::PatternKind,
    target_id: GeometryHandleId,
    args: &[(String, reify_ir::CompiledExpr)],
    env: &OpEnv<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<reify_ir::GeometryOp, String> {
    // Every argument is read, in source order, before any `?`, so every bad
    // direction, count and bare spacing is reported in one build.
    let direction1 = required_direction_arg(
        "direction1",
        kind,
        args,
        env,
        diagnostics,
    )
    .map(|unit| unit.components());
    let count1 = required_pattern_count(
        "count1",
        kind,
        args,
        env,
        diagnostics,
    );
    // LENGTH-required: a bare/dimensionless spacing is rejected (op dropped)
    // instead of silently read as SI metres; the IR/kernel spacing
    // representation is unchanged.
    let spacing1 = required_length_value(
        "spacing1",
        kind,
        args,
        env,
        diagnostics,
    );
    let direction2 = required_direction_arg(
        "direction2",
        kind,
        args,
        env,
        diagnostics,
    )
    .map(|unit| unit.components());
    let count2 = required_pattern_count(
        "count2",
        kind,
        args,
        env,
        diagnostics,
    );
    let spacing2 = required_length_value(
        "spacing2",
        kind,
        args,
        env,
        diagnostics,
    );
    Ok(reify_ir::GeometryOp::LinearPattern2D {
        target: target_id,
        direction1: direction1?,
        count1: count1?,
        spacing1: spacing1?,
        direction2: direction2?,
        count2: count2?,
        spacing2: spacing2?,
    })
}

fn pattern_arbitrary(
    kind: &reify_compiler::PatternKind,
    target_id: GeometryHandleId,
    args: &[(String, reify_ir::CompiledExpr)],
    env: &OpEnv<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<reify_ir::GeometryOp, String> {
    // List form: arbitrary_pattern(target, transforms: List<Transform<3>>).
    // Each element decodes via decompose_transform_to_arrays (same decode
    // transform_apply uses for a single Transform<3>); any invalid element,
    // non-List value, or empty list is a graceful drop (Warning + Err),
    // mirroring transform_apply's convention rather than fabricating a
    // default transform.
    if args.iter().any(|(name, _)| name == "transform_list") {
        let value = eval_named_arg(
            "transform_list",
            kind,
            args,
            env,
            diagnostics,
        )
        .ok_or_else(|| format!("{kind}: 'transform_list' arg is missing"))?;
        let reify_ir::Value::List(elements) = &value else {
            diagnostics.push(Diagnostic::warning(format!(
                "{kind} dropped: 'transform_list' arg is not a List<Transform<3>>"
            )));
            return Err(format!(
                "{kind}: 'transform_list' arg is not a List<Transform<3>>"
            ));
        };
        if elements.is_empty() {
            diagnostics.push(Diagnostic::warning(format!(
                "{kind} dropped: 'transform_list' is empty"
            )));
            return Err(format!("{kind}: 'transform_list' is empty"));
        }
        let mut transforms = Vec::with_capacity(elements.len());
        for element in elements {
            // The second LOUD route into the ζ/R8 gate (task 5747). The
            // early-return-on-first-bad-element behaviour is UNCHANGED: a partial
            // pattern is worse than a dropped op, and the all-failures-at-once
            // discipline applies WITHIN one transform's triple — which
            // `accept_length_point3` already provides — not ACROSS list elements,
            // where widening it would turn one bad transform into a storm.
            transforms.push(accept_transform_to_arrays(
                element,
                kind,
                &|diagnostics: &mut Vec<Diagnostic>| {
                    diagnostics.push(Diagnostic::warning(format!(
                        "{kind} dropped: 'transform_list' element is not a valid Transform<3>"
                    )));
                    format!("{kind}: 'transform_list' element is not a valid Transform<3>")
                },
                diagnostics,
            )?);
        }
        return Ok(reify_ir::GeometryOp::ArbitraryPattern {
            target: target_id,
            transforms,
        });
    }

    // The SCALAR-TRIPLE form below is deliberately untouched by ζ/5747: its
    // `t{i}_dx/dy/dz` offsets are already LENGTH-gated by task 5744's
    // `required_length_args` group read (see the comment inside the loop), so it
    // reaches the SAME Contract C chokepoint by the NAMED-ARG route while the
    // list form above reaches it by the decoded-value route.
    let mut transforms = Vec::new();
    let mut idx = 0;
    loop {
        let dx_name = format!("t{}_dx", idx);
        if !args.iter().any(|(name, _)| name == &dx_name) {
            break;
        }
        // Offsets are translations (length-semantic): require a finite LENGTH
        // Scalar per component. A bare/dimensionless offset is rejected (op
        // dropped) rather than silently read as SI metres by `Value::as_f64`.
        //
        // ONE GROUP READ, not three `?`-chained single-slot calls (esc-5743-4,
        // discharged by task 5744): an offset triple is written as one gesture,
        // so a bare triple is usually bare in every member and the chained form
        // named only `t{idx}_dx` per build — three edit-build cycles to fix one
        // line. `required_length_args` evaluates every member (each pushing its
        // own diagnostic) and returns only the FIRST error, so the caller-facing
        // `Err` wording and its `Unresolved`-beats-a-later-`Invalid` precedence
        // are unchanged. The all-at-once guarantee holds WITHIN one call, so the
        // loop still stops at the first bad transform — deliberately, since
        // widening it would turn one bad transform into a diagnostic storm.
        //
        // Naming the two siblings as locals (rather than passing temporaries)
        // is what lets the array borrow them; it also drops the closure and with
        // it the `&mut diagnostics` capture that `required_length_args`' BORROW
        // ORDERING note warns about, satisfying that contract by construction.
        let dy_name = format!("t{}_dy", idx);
        let dz_name = format!("t{}_dz", idx);
        let [dx, dy, dz] = required_length_args(
            [&dx_name, &dy_name, &dz_name],
            kind,
            args,
            env,
            diagnostics,
        )?;
        // Scalar-triple form: translation-only, so the rotation quaternion is
        // identity. Mirrors `ApplyTransform`'s scalar-first `[qw,qx,qy,qz]`.
        transforms.push(([1.0, 0.0, 0.0, 0.0], [dx, dy, dz]));
        idx += 1;
    }
    if transforms.is_empty() {
        return Err("ArbitraryPattern has no transforms".into());
    }
    Ok(reify_ir::GeometryOp::ArbitraryPattern {
        target: target_id,
        transforms,
    })
}

/// Compile a pattern op: one exhaustive match over `PatternKind` (no `_` arm), so a new
/// variant is a compile error here until it is routed to its compile fn.
/// A catch-all arm fails clippy: `wildcard_enum_match_arm` catches one standing in for two
/// or more variants, and `match_wildcard_for_single_variants` catches one standing in for one.
#[deny(
    clippy::wildcard_enum_match_arm,
    clippy::match_wildcard_for_single_variants
)]
pub(super) fn compile_pattern(
    kind: &reify_compiler::PatternKind,
    target_id: GeometryHandleId,
    args: &[(String, reify_ir::CompiledExpr)],
    env: &OpEnv<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<reify_ir::GeometryOp, String> {
    use reify_compiler::PatternKind;
    match kind {
        PatternKind::Linear => pattern_linear(kind, target_id, args, env, diagnostics),
        PatternKind::Circular => pattern_circular(kind, target_id, args, env, diagnostics),
        PatternKind::Mirror => pattern_mirror(kind, target_id, args, env, diagnostics),
        PatternKind::Linear2D => pattern_linear2d(kind, target_id, args, env, diagnostics),
        PatternKind::Arbitrary => pattern_arbitrary(kind, target_id, args, env, diagnostics),
    }
}
