//! The transform family: `translate`, `rotate`, `scale` (uniform, and the
//! per-axis `ScaleNonUniform` form), `rotate_around`, `apply_transform` and
//! `affine_apply`, each compiled by a `transform_*` fn that
//! [`compile_transform`]'s exhaustive match over `TransformKind` dispatches to.

use reify_core::Diagnostic;
use reify_ir::GeometryHandleId;

use crate::op_env::OpEnv;
use crate::geometry_ops::pose::{accept_transform_to_arrays, decode_orientation_to_axis_angle};
use crate::geometry_ops::args::named::{
    accept_dimensionless_value, eval_named_arg, required_angle_arg, required_args_with,
    required_dimensionless_arg, required_direction_arg, required_length_args,
    required_length_point3_arg,
};

fn transform_translate(
    kind: &reify_compiler::TransformKind,
    target_id: GeometryHandleId,
    args: &[(String, reify_ir::CompiledExpr)],
    env: &OpEnv<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<reify_ir::GeometryOp, String> {
    // Every component of a translation is length-semantic (a displacement in
    // space), so ALL THREE are gated and no `f64_arg` closure survives here.
    let [dx, dy, dz] = required_length_args(
        ["dx", "dy", "dz"],
        kind,
        args,
        env,
        diagnostics,
    )?;
    Ok(reify_ir::GeometryOp::Translate {
        target: target_id,
        dx,
        dy,
        dz,
    })
}

fn transform_rotate(
    kind: &reify_compiler::TransformKind,
    target_id: GeometryHandleId,
    args: &[(String, reify_ir::CompiledExpr)],
    env: &OpEnv<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<reify_ir::GeometryOp, String> {
    if args.iter().any(|(n, _)| n == "orientation") {
        let v = eval_named_arg("orientation", kind, args, env, diagnostics)
            .ok_or_else(|| "rotate: 'orientation' arg is missing".to_string())?;
        match decode_orientation_to_axis_angle(&v) {
            Some((axis, angle_rad)) => Ok(reify_ir::GeometryOp::Rotate {
                target: target_id,
                axis,
                angle_rad,
            }),
            None => {
                diagnostics.push(Diagnostic::warning(
                    "rotate dropped: 'orientation' arg is not a valid Orientation<3>"
                        .to_string(),
                ));
                Err("rotate: 'orientation' arg is not a valid Orientation<3>".into())
            }
        }
    } else {
        // Both are read before either `?`: a bad axis must not hide a bare angle.
        let axis =
            required_direction_arg("axis", kind, args, env, diagnostics)
                .map(|unit| unit.components());
        let angle_rad = required_angle_arg(
            "angle",
            kind,
            args,
            env,
            diagnostics,
        );
        Ok(reify_ir::GeometryOp::Rotate {
            target: target_id,
            axis: axis?,
            angle_rad: angle_rad?,
        })
    }
}

fn transform_scale(
    kind: &reify_compiler::TransformKind,
    target_id: GeometryHandleId,
    args: &[(String, reify_ir::CompiledExpr)],
    env: &OpEnv<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<reify_ir::GeometryOp, String> {
    let factor = required_dimensionless_arg("factor", kind, args, env, diagnostics)?;
    if factor < 0.0 {
        diagnostics.push(Diagnostic::warning(format!(
            "scale dropped: factor={} is negative (must be positive)",
            factor
        )));
        return Err("scale factor is negative".into());
    }
    if factor == 0.0 {
        diagnostics.push(Diagnostic::warning(
            "scale dropped: factor=0 produces degenerate \
             (zero-volume) geometry (must be > 0)"
                .to_string(),
        ));
        return Err("scale factor is zero (degenerate)".into());
    }
    Ok(reify_ir::GeometryOp::Scale {
        target: target_id,
        factor,
    })
}

fn transform_rotate_around(
    kind: &reify_compiler::TransformKind,
    target_id: GeometryHandleId,
    args: &[(String, reify_ir::CompiledExpr)],
    env: &OpEnv<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<reify_ir::GeometryOp, String> {
    // All three are read before any `?`: a bad pivot or axis must not hide a
    // bare angle.
    let point = required_length_point3_arg(
        "pivot",
        ["pivot.x", "pivot.y", "pivot.z"],
        kind,
        args,
        env,
        diagnostics,
    );
    let axis = required_direction_arg("axis", kind, args, env, diagnostics)
        .map(|unit| unit.components());
    let angle_rad = required_angle_arg(
        "angle",
        kind,
        args,
        env,
        diagnostics,
    );
    Ok(reify_ir::GeometryOp::RotateAround {
        target: target_id,
        point: point?,
        axis: axis?,
        angle_rad: angle_rad?,
    })
}

fn transform_apply(
    kind: &reify_compiler::TransformKind,
    target_id: GeometryHandleId,
    args: &[(String, reify_ir::CompiledExpr)],
    env: &OpEnv<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<reify_ir::GeometryOp, String> {
    match eval_named_arg(
        "transform",
        kind,
        args,
        env,
        diagnostics,
    ) {
        // The LOUD route into the ζ/R8 gate: a wrong-DIMENSION translation gets
        // the C1 units diagnostic naming `translation.x|y|z`, while a wrong
        // SHAPE keeps its pre-ζ Warning and `Err` byte-identical via the closure
        // below (which both pushes and returns).
        Some(v) => accept_transform_to_arrays(
            &v,
            "apply_transform",
            &|diagnostics: &mut Vec<Diagnostic>| {
                diagnostics.push(Diagnostic::warning(
                    "apply_transform dropped: 'transform' arg is not a valid Transform<3>"
                        .to_string(),
                ));
                "apply_transform: 'transform' arg is not a valid Transform<3>".to_string()
            },
            diagnostics,
        )
        .map(|(rotation, translation)| reify_ir::GeometryOp::ApplyTransform {
            target: target_id,
            rotation,
            translation,
        }),
        None => {
            Err("apply_transform: 'transform' arg is missing".into())
        }
    }
}

/// Sarrus / cofactor-expansion determinant of a row-major 3×3 matrix.
///
/// Mirrors `reify_stdlib::matrix::mat3_det` (the production formula backing
/// the `determinant` builtin's `AffineMap` arm), which is `pub(crate)` to
/// that crate — this local copy keeps `transform_affine_apply`'s singular-map
/// guard inside reify-eval, same rationale as `decompose_transform_to_arrays`.
/// `affine_apply_linear_det_matches_stdlib_determinant_builtin` (below) is a
/// cross-check test pinning the two formulas to agree, since they cannot
/// share a single source of truth across the crate boundary.
fn affine_apply_linear_det(m: [[f64; 3]; 3]) -> f64 {
    let [[a, b, c], [d, e, f], [g, h, i]] = m;
    a * (e * i - f * h) - b * (d * i - f * g) + c * (d * h - e * g)
}

fn transform_affine_apply(
    kind: &reify_compiler::TransformKind,
    target_id: GeometryHandleId,
    args: &[(String, reify_ir::CompiledExpr)],
    env: &OpEnv<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<reify_ir::GeometryOp, String> {
    match eval_named_arg(
        "map",
        kind,
        args,
        env,
        diagnostics,
    ) {
        Some(reify_ir::Value::AffineMap { linear, translation }) => {
            // Epsilon (not exact `== 0.0`) guard: a near-singular linear part
            // (e.g. det ~ 1e-300, or a matrix degenerate only up to
            // floating-point round-off) is nonzero and would otherwise slip
            // past an exact-equality check straight through to OCCT's
            // gp_GTrsf/BRepBuilderAPI_GTransform, surfacing as a raw
            // OperationFailed error (or worse, invalid/non-manifold geometry)
            // instead of this graceful diagnostic drop.
            const SINGULAR_DET_EPSILON: f64 = 1e-12;
            if affine_apply_linear_det(linear).abs() < SINGULAR_DET_EPSILON {
                diagnostics.push(Diagnostic::warning(
                    "affine_apply dropped: linear part is singular (det=0)".to_string(),
                ));
                return Err("affine_apply: linear part is singular (det=0)".into());
            }
            Ok(reify_ir::GeometryOp::AffineApply {
                target: target_id,
                linear,
                translation,
            })
        }
        Some(_) => {
            diagnostics.push(Diagnostic::warning(
                "affine_apply dropped: 'map' arg is not a valid AffineMap".to_string(),
            ));
            Err("affine_apply: 'map' arg is not a valid AffineMap".into())
        }
        None => Err("affine_apply: 'map' arg is missing".into()),
    }
}

/// Lower the per-axis (non-rigid) `scale(geometry, factors: Vector3<Real>)`
/// overload to `GeometryOp::ScaleNonUniform`. Mirrors `transform_affine_apply`:
/// evaluate the `factors` arg and decode it to `[sx, sy, sz]`, reading each
/// component through [`accept_dimensionless_value`]: a unit on one is a coded
/// `DimensionedArgRejected` Error, and a non-finite one a Warning. Only a zero
/// component takes the graceful "scale dropped" path, rather than reaching the
/// kernel. Negative components (reflections) are valid and pass through
/// unchanged.
fn transform_scale_non_uniform(
    kind: &reify_compiler::TransformKind,
    target_id: GeometryHandleId,
    args: &[(String, reify_ir::CompiledExpr)],
    env: &OpEnv<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<reify_ir::GeometryOp, String> {
    let value = eval_named_arg(
        "factors",
        kind,
        args,
        env,
        diagnostics,
    )
    .ok_or_else(|| "scale: 'factors' arg is missing".to_string())?;

    let components: Option<&[reify_ir::Value; 3]> = match &value {
        reify_ir::Value::Vector(items) => items.as_slice().try_into().ok(),
        _ => None,
    };
    let Some([x, y, z]) = components else {
        diagnostics.push(Diagnostic::warning(
            "scale dropped: 'factors' arg is not a valid Vec3 of dimensionless reals".to_string(),
        ));
        return Err("scale: 'factors' arg is not a valid Vec3".into());
    };

    let [sx, sy, sz] = required_args_with(
        [("factors.x", x), ("factors.y", y), ("factors.z", z)],
        |(name, component)| accept_dimensionless_value(name, kind, component, diagnostics),
    )?;

    if sx == 0.0 || sy == 0.0 || sz == 0.0 {
        diagnostics.push(Diagnostic::warning(format!(
            "scale dropped: factors=({sx}, {sy}, {sz}) must be finite and non-zero \
             (produces degenerate zero-volume geometry otherwise)"
        )));
        return Err(format!(
            "scale factors must be finite and non-zero, got ({sx}, {sy}, {sz})"
        ));
    }

    Ok(reify_ir::GeometryOp::ScaleNonUniform {
        target: target_id,
        sx,
        sy,
        sz,
    })
}

/// Compile a transform op: one exhaustive match over `TransformKind` (no `_` arm), so a new
/// variant is a compile error here until it is routed to its compile fn.
/// A catch-all arm fails clippy: `wildcard_enum_match_arm` catches one standing in for two
/// or more variants, and `match_wildcard_for_single_variants` catches one standing in for one.
#[deny(
    clippy::wildcard_enum_match_arm,
    clippy::match_wildcard_for_single_variants
)]
pub(super) fn compile_transform(
    kind: &reify_compiler::TransformKind,
    target_id: GeometryHandleId,
    args: &[(String, reify_ir::CompiledExpr)],
    env: &OpEnv<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<reify_ir::GeometryOp, String> {
    use reify_compiler::TransformKind;
    match kind {
        TransformKind::Translate => transform_translate(kind, target_id, args, env, diagnostics),
        TransformKind::Rotate => transform_rotate(kind, target_id, args, env, diagnostics),
        TransformKind::Scale => transform_scale(kind, target_id, args, env, diagnostics),
        TransformKind::RotateAround => {
            transform_rotate_around(kind, target_id, args, env, diagnostics)
        }
        TransformKind::ApplyTransform => transform_apply(kind, target_id, args, env, diagnostics),
        TransformKind::AffineApply => {
            transform_affine_apply(kind, target_id, args, env, diagnostics)
        }
        TransformKind::ScaleNonUniform => {
            transform_scale_non_uniform(kind, target_id, args, env, diagnostics)
        }
    }
}

#[cfg(test)]
mod tests;
