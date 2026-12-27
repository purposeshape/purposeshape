//! The primitive family: `box`, `cylinder`, `sphere`, `tube`, `cone`, `wedge`,
//! `torus` and `half_space`, each compiled by a `prim_*` fn that
//! [`compile_primitive`]'s exhaustive match over `PrimitiveKind` dispatches to.

use reify_core::Diagnostic;

use crate::op_env::OpEnv;
use crate::geometry_ops::args::named::{
    required_direction_arg, required_length_arg, required_length_point3_arg,
    required_length_values, required_lengths,
};

fn prim_box(
    kind: &reify_compiler::PrimitiveKind,
    args: &[(String, reify_ir::CompiledExpr)],
    env: &OpEnv<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<reify_ir::GeometryOp, String> {
    // ONE grouped read, not three `?`-chained ones: a bare `box(20, 20, 10)`
    // is bare in every dimension, so every failing slot must be diagnosed in a
    // single build (see `required_lengths`).
    let [size_x, size_y, size_z] = required_lengths(
        ["size_x", "size_y", "size_z"],
        kind,
        args,
        env,
        diagnostics,
    )?;
    Ok(reify_ir::GeometryOp::Box {
        size_x,
        size_y,
        size_z,
    })
}

fn prim_cylinder(
    kind: &reify_compiler::PrimitiveKind,
    args: &[(String, reify_ir::CompiledExpr)],
    env: &OpEnv<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<reify_ir::GeometryOp, String> {
    let [radius, height] = required_length_values(
        ["radius", "height"],
        kind,
        args,
        env,
        diagnostics,
    )?;
    Ok(reify_ir::GeometryOp::Cylinder { radius, height })
}

fn prim_sphere(
    kind: &reify_compiler::PrimitiveKind,
    args: &[(String, reify_ir::CompiledExpr)],
    env: &OpEnv<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<reify_ir::GeometryOp, String> {
    // One gated slot, so the singular form is the whole set — nothing to
    // short-circuit past.
    Ok(reify_ir::GeometryOp::Sphere {
        radius: required_length_arg(
            "radius", kind, args, env, diagnostics,
        )?,
    })
}

fn prim_tube(
    kind: &reify_compiler::PrimitiveKind,
    args: &[(String, reify_ir::CompiledExpr)],
    env: &OpEnv<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<reify_ir::GeometryOp, String> {
    let [outer_r, inner_r, height] = required_length_values(
        ["outer_r", "inner_r", "height"],
        kind,
        args,
        env,
        diagnostics,
    )?;
    Ok(reify_ir::GeometryOp::Tube {
        outer_r,
        inner_r,
        height,
    })
}

fn prim_cone(
    kind: &reify_compiler::PrimitiveKind,
    args: &[(String, reify_ir::CompiledExpr)],
    env: &OpEnv<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<reify_ir::GeometryOp, String> {
    let [bottom_radius, top_radius, height] = required_length_values(
        ["bottom_radius", "top_radius", "height"],
        kind,
        args,
        env,
        diagnostics,
    )?;
    Ok(reify_ir::GeometryOp::Cone {
        bottom_radius,
        top_radius,
        height,
    })
}

fn prim_wedge(
    kind: &reify_compiler::PrimitiveKind,
    args: &[(String, reify_ir::CompiledExpr)],
    env: &OpEnv<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<reify_ir::GeometryOp, String> {
    let [width, depth, height, top_width] = required_length_values(
        ["width", "depth", "height", "top_width"],
        kind,
        args,
        env,
        diagnostics,
    )?;
    Ok(reify_ir::GeometryOp::Wedge {
        width,
        depth,
        height,
        top_width,
    })
}

fn prim_torus(
    kind: &reify_compiler::PrimitiveKind,
    args: &[(String, reify_ir::CompiledExpr)],
    env: &OpEnv<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<reify_ir::GeometryOp, String> {
    let [major_radius, minor_radius] = required_length_values(
        ["major_radius", "minor_radius"],
        kind,
        args,
        env,
        diagnostics,
    )?;
    Ok(reify_ir::GeometryOp::Torus {
        major_radius,
        minor_radius,
    })
}

fn prim_half_space(
    kind: &reify_compiler::PrimitiveKind,
    args: &[(String, reify_ir::CompiledExpr)],
    env: &OpEnv<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<reify_ir::GeometryOp, String> {
    // Both are read before either `?`, so a bad normal and a bare origin are
    // reported in one build.
    let origin = required_length_point3_arg(
        "origin",
        ["origin.x", "origin.y", "origin.z"],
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
    );
    let [px, py, pz] = origin?.map(reify_ir::Value::length);
    let [nx, ny, nz] = normal?.components().map(reify_ir::Value::Real);
    Ok(reify_ir::GeometryOp::HalfSpace {
        px,
        py,
        pz,
        nx,
        ny,
        nz,
    })
}

/// Compile a primitive op: one exhaustive match over `PrimitiveKind` (no `_` arm),
/// so a new variant is a compile error here until it is routed to its `prim_*` fn.
/// A catch-all arm fails clippy: `wildcard_enum_match_arm` catches one standing in for two
/// or more variants, and `match_wildcard_for_single_variants` catches one standing in for one.
#[deny(
    clippy::wildcard_enum_match_arm,
    clippy::match_wildcard_for_single_variants
)]
pub(super) fn compile_primitive(
    kind: &reify_compiler::PrimitiveKind,
    args: &[(String, reify_ir::CompiledExpr)],
    env: &OpEnv<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<reify_ir::GeometryOp, String> {
    use reify_compiler::PrimitiveKind;
    match kind {
        PrimitiveKind::Box => prim_box(kind, args, env, diagnostics),
        PrimitiveKind::Cylinder => prim_cylinder(kind, args, env, diagnostics),
        PrimitiveKind::Sphere => prim_sphere(kind, args, env, diagnostics),
        PrimitiveKind::Tube => prim_tube(kind, args, env, diagnostics),
        PrimitiveKind::Cone => prim_cone(kind, args, env, diagnostics),
        PrimitiveKind::Wedge => prim_wedge(kind, args, env, diagnostics),
        PrimitiveKind::Torus => prim_torus(kind, args, env, diagnostics),
        PrimitiveKind::HalfSpace => prim_half_space(kind, args, env, diagnostics),
    }
}
