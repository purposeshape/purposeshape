//! The primitive family: `box`, `cylinder`, `sphere`, `tube`, `cone`, `wedge`,
//! `torus` and `half_space`, each compiled by a `prim_*` fn registered in
//! `PRIMITIVE_COMPILERS`.

use reify_core::Diagnostic;

use crate::op_env::OpEnv;
use crate::geometry_ops::args::named::{
    required_direction_arg, required_length_point3_arg, required_length_value,
    required_length_values,
};

use super::dispatch_table::lock_dispatch_table;

type PrimitiveCompileFn = fn(
    kind: &reify_compiler::PrimitiveKind,
    args: &[(String, reify_ir::CompiledExpr)],
    env: &OpEnv<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<reify_ir::GeometryOp, String>;

fn prim_box(
    kind: &reify_compiler::PrimitiveKind,
    args: &[(String, reify_ir::CompiledExpr)],
    env: &OpEnv<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<reify_ir::GeometryOp, String> {
    // ONE grouped read, not three `?`-chained ones: a bare `box(20, 20, 10)`
    // is bare in every dimension, so every failing slot must be diagnosed in a
    // single build (see `required_length_values`).
    let [size_x, size_y, size_z] = required_length_values(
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
        radius: required_length_value(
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

pub(super) static PRIMITIVE_COMPILERS: &[(reify_compiler::PrimitiveKind, PrimitiveCompileFn)] = &[
    (reify_compiler::PrimitiveKind::Box, prim_box),
    (reify_compiler::PrimitiveKind::Cylinder, prim_cylinder),
    (reify_compiler::PrimitiveKind::Sphere, prim_sphere),
    (reify_compiler::PrimitiveKind::Tube, prim_tube),
    (reify_compiler::PrimitiveKind::Cone, prim_cone),
    (reify_compiler::PrimitiveKind::Wedge, prim_wedge),
    (reify_compiler::PrimitiveKind::Torus, prim_torus),
    (reify_compiler::PrimitiveKind::HalfSpace, prim_half_space),
];
lock_dispatch_table!(PRIMITIVE_COMPILERS, reify_compiler::PrimitiveKind);

pub(super) fn lookup_primitive(kind: reify_compiler::PrimitiveKind) -> Option<PrimitiveCompileFn> {
    PRIMITIVE_COMPILERS.iter().find(|(k, _)| *k == kind).map(|(_, f)| *f)
}
