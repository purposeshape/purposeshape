//! Geometry operation compilation: evaluates CompiledGeometryOp into runtime GeometryOp.
//!
//! Free functions with no Engine coupling — they read their arguments through an
//! `OpEnv` (values, functions, meta_map) passed as a plain argument.
//!
//! The family children, one op family per file, each with its `*_COMPILERS`
//! dispatch table: `primitive`, `profile`, `curve`, `transform`, `pattern`,
//! `modify`, `sweep`; plus `geom_ref` (GeomRef resolution) and
//! `dispatch_table` (`lock_dispatch_table!`).

use std::collections::HashMap;

use reify_core::Diagnostic;
use reify_ir::GeometryHandleId;
// Only `compile_geometry_op` names `ValueMap` bare, and it shares this gate.
#[cfg(any(test, feature = "test-instrumentation"))]
use reify_ir::ValueMap;

use crate::geometry_ops::args::named::{
    GridCoordName, accept_length_point3, eval_named_arg, lookup_named_arg_value,
    optional_length_value,
};
use crate::op_env::OpEnv;
// TRANSITIONAL reach-back to the parent: each family step removes its own
// entry, and step-16 removes the last one.
use super::{instance_member_not_yet_realized, lookup_sweep};

mod dispatch_table;
mod primitive;
mod profile;
mod curve;
mod transform;
mod pattern;
mod modify;
mod sweep;

/// [`compile_geometry_op_in`] over an [`OpEnv`] built from the three
/// evaluation inputs, for the unit tests and the characterization probe.
#[cfg(any(test, feature = "test-instrumentation"))]
pub(crate) fn compile_geometry_op(
    op: &reify_compiler::CompiledGeometryOp,
    values: &ValueMap,
    step_handles: &[GeometryHandleId],
    functions: &[reify_ir::CompiledFunction],
    meta_map: &crate::op_env::MetaMap,
    named_steps: &HashMap<String, reify_ir::KernelHandle>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<reify_ir::GeometryOp, String> {
    let env = OpEnv::new(values, functions, meta_map);
    compile_geometry_op_in(op, &env, step_handles, named_steps, diagnostics)
}

/// Translate a compiled geometry operation into a runtime `GeometryOp` by
/// evaluating its argument expressions against the current value environment.
///
/// # Failure semantics and the silent-defaults convention
///
/// Returns `Err(reason)` — rather than `Ok` with a fabricated default — when
/// evaluation is incomplete: a required argument is absent, a value is
/// non-finite, a `GeomRef` cannot be resolved, or an arm-level validation
/// guard fires (e.g. negative scale factor, degenerate extrude distance,
/// degenerate revolve angle).
///
/// This is the intentional, convention-aligned alternative to silent defaults
/// (see `review/briefing.yaml` line 9 and project norm
/// `feedback_silent_defaults_pattern`, which forbids patterns like
/// `unwrap_or(Value::Undef)` or `unwrap_or(0.0)` that silently fabricate a
/// plausible-but-wrong value).  An `Err` propagates "evaluation is
/// incomplete" to the caller without inventing geometry the user never asked for.
///
/// ## Warning-then-propagate discipline
///
/// The error is never *silent* at its origin point.  Before each `Err`
/// escapes, a `Warning`-severity `Diagnostic` is pushed (by the helpers
/// [`eval_named_arg`] for missing args and the dimension-checked readers for
/// non-finite ones, or by the arm-level validation guards for semantic
/// failures).  The
/// `Err(String)` is a short *summary* the caller uses for its one
/// `Error`-severity diagnostic; the `Warning` carries the full, per-argument
/// explanation.
///
/// # Ordering invariant for `env.functions`
///
/// `env.functions` is the slice of [`reify_ir::CompiledFunction`]s from the module.  The
/// evaluator passes the *full* module-level slice so that any expression
/// inside an op's args can reference user-defined functions by index.
/// Forward references within the same structure are resolved during
/// compilation (name → index), so the slice must preserve declaration order
/// to keep indices valid.  Callers that construct a partial functions slice
/// (e.g. for testing) must ensure indices in compiled expressions stay
/// in-bounds or the lookup will silently return `Value::Undef`.
pub(crate) fn compile_geometry_op_in(
    op: &reify_compiler::CompiledGeometryOp,
    env: &OpEnv<'_>,
    step_handles: &[GeometryHandleId],
    named_steps: &HashMap<String, reify_ir::KernelHandle>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<reify_ir::GeometryOp, String> {
    use reify_compiler::{BooleanOp, CompiledGeometryOp, GeomRef};

    // Helper: resolve a GeomRef to a handle.
    //
    // GeomRef::Step(idx) — looks up in the per-realization step_handles slice.
    // GeomRef::Sub(name) — looks up in named_steps (name → handle built by the
    //   engine as each named realization completes).  On miss returns Err; no
    //   Warning diagnostic is emitted here — the caller (execute_realization_ops)
    //   emits a single Error-severity diagnostic per failed op.  This follows the
    //   "no Warning at origin, single Error at caller" convention documented in
    //   the `compile_geometry_op` doc-comment above.
    let resolve_geom_ref = |r: &GeomRef,
                            step_handles: &[GeometryHandleId]|
     -> Result<GeometryHandleId, String> {
        match r {
            GeomRef::Step(idx) => step_handles
                .get(*idx)
                .copied()
                .filter(|h| *h != GeometryHandleId::INVALID)
                .ok_or_else(|| {
                    format!(
                        "unresolvable GeomRef::Step({}) — index out of bounds or INVALID handle",
                        idx
                    )
                }),
            // GeomRef::Sub(name) — look up the handle in the caller-supplied
            // named_steps map.  The map is populated by the engine as each
            // named realization completes (see execute_realization_ops).
            //
            // No Warning diagnostic at origin: on miss this arm returns
            // Err(String) and emits NO diagnostic.  The caller
            // (execute_realization_ops) converts the Err into a single
            // Error-severity diagnostic per failed op, consistent with the
            // "no Warning at origin, single Error at caller" convention
            // documented in the `compile_geometry_op` doc-comment.
            // Pinned by compile_geometry_op_sub_ref_unknown_name_returns_err_no_warning.
            // GeomRef::Sub resolves via named_steps[name].  Two namespaces share
            // this arm — both are keyed by bare `name`, but their population sites differ:
            //
            //   • Bare key `"b"` (no '.'): same-structure sibling realization.
            //     `named_steps["b"]` is populated by the `b` realization's executor
            //     (engine_build.rs) before `f`'s executor runs.  The Kahn schedule
            //     (engine_fixpoint.rs) guarantees `b` precedes `f` via the explicit
            //     sibling→sibling realization edge added by task #4668 step-4
            //     (`resolve_sibling_ref` in deps.rs).  Emitted by the compiler's
            //     sibling pre-check (task #4668 step-2, geometry.rs).
            //
            //   • Compound key `"sub.member"` (contains '.'): cross-component
            //     reference (`self.<sub>.<member>`).  `named_steps["sub.member"]` is
            //     seeded by the child template's realization executor via the compound
            //     key injection path in engine_build.rs.
            //
            // Identifiers in the DSL never contain '.', so the two namespaces are
            // disjoint by construction — no collision is possible.
            //
            // Bare keys (0 dots) are same-structure siblings; compound keys (1 dot)
            // are cross-sub references.  Keys with 2+ dots, or leading/trailing
            // dots, cannot originate from the compiler (DSL identifiers contain
            // no '.'; compound keys are constructed as "sub"+"."+"member" by
            // `try_resolve_cross_sub_geom_ref`).
            GeomRef::Sub(name) => {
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
            GeomRef::InstanceMember(m) => Err(instance_member_not_yet_realized(m)),
        }
    };

    match op {
        CompiledGeometryOp::Primitive { kind, args } => primitive::lookup_primitive(*kind)
            .ok_or_else(|| format!("no registered compiler for {:?}", kind))?
            (kind, args, env, diagnostics),
        CompiledGeometryOp::Boolean { op, left, right } => {
            // Fail-fast: `?` on `left` short-circuits before `right` is resolved,
            // so at most one "unresolvable GeomRef::Step" Error surfaces per
            // Boolean op. Pinned by
            // `build_boolean_{union,difference,intersection}_unresolved_*_no_kernel_error`
            // in `tests/geometry_error_handling.rs`.
            let left_id = resolve_geom_ref(left, step_handles)?;
            let right_id = resolve_geom_ref(right, step_handles)?;
            match op {
                BooleanOp::Union => Ok(reify_ir::GeometryOp::Union {
                    left: left_id,
                    right: right_id,
                }),
                BooleanOp::Difference => Ok(reify_ir::GeometryOp::Difference {
                    left: left_id,
                    right: right_id,
                }),
                BooleanOp::Intersection => Ok(reify_ir::GeometryOp::Intersection {
                    left: left_id,
                    right: right_id,
                }),
            }
        }
        // The `difference` peephole's product: base first, then every tool,
        // each resolved fail-fast like a Boolean operand. The checked
        // constructor holds the runtime op's operand invariant.
        CompiledGeometryOp::BatchDifference { base, tools } => {
            let base_id = resolve_geom_ref(base, step_handles)?;
            let tool_ids = tools
                .iter()
                .map(|t| resolve_geom_ref(t, step_handles))
                .collect::<Result<Vec<_>, _>>()?;
            reify_ir::GeometryOp::batch_difference(base_id, tool_ids).map_err(|e| e.to_string())
        }
        CompiledGeometryOp::Modify { kind, target, args } => {
            let target_id = resolve_geom_ref(target, step_handles)?;
            modify::lookup_modify(*kind)
                .ok_or_else(|| format!("no registered compiler for {:?}", kind))?
                (kind, target_id, args, env, diagnostics)
        }
        CompiledGeometryOp::Transform { kind, target, args } => {
            let target_id = resolve_geom_ref(target, step_handles)?;
            transform::lookup_transform(*kind)
                .ok_or_else(|| format!("no registered compiler for {:?}", kind))?
                (kind, target_id, args, env, diagnostics)
        }
        CompiledGeometryOp::Pattern { kind, target, args } => {
            let target_id = resolve_geom_ref(target, step_handles)?;
            pattern::lookup_pattern(*kind)
                .ok_or_else(|| format!("no registered compiler for {:?}", kind))?
                (kind, target_id, args, env, diagnostics)
        }
        CompiledGeometryOp::Sweep {
            kind,
            profiles,
            args,
        } => {
            lookup_sweep(*kind)
                .ok_or_else(|| format!("no registered compiler for {:?}", kind))?
                (kind, profiles, step_handles, named_steps, args, env, diagnostics)
        }
        CompiledGeometryOp::Curve { kind, args } => {
            curve::lookup_curve(*kind)
                .ok_or_else(|| format!("no registered compiler for {:?}", kind))?
                (kind, args, env, diagnostics)
        }
        CompiledGeometryOp::Profile { kind, args } => {
            profile::lookup_profile(*kind)
                .ok_or_else(|| format!("no registered compiler for {:?}", kind))?
                (kind, args, env, diagnostics)
        }
        // u_degree, v_degree) and constructs reify_ir::GeometryOp::NurbsSurface.
        CompiledGeometryOp::Surface { kind, args } => {
            use reify_compiler::SurfaceKind;
            match kind {
                SurfaceKind::Nurbs => {
                    // Evaluate all 6 named args to Values (sequential, each borrow
                    // of `diagnostics` ends before the next call).
                    let cp_val = eval_named_arg(
                        "control_points", kind, args, env, diagnostics,
                    )
                    .ok_or_else(|| "nurbs_surface: missing control_points argument".to_string())?;
                    let w_val = eval_named_arg(
                        "weights", kind, args, env, diagnostics,
                    )
                    .ok_or_else(|| "nurbs_surface: missing weights argument".to_string())?;
                    let uk_val = eval_named_arg(
                        "u_knots", kind, args, env, diagnostics,
                    )
                    .ok_or_else(|| "nurbs_surface: missing u_knots argument".to_string())?;
                    let vk_val = eval_named_arg(
                        "v_knots", kind, args, env, diagnostics,
                    )
                    .ok_or_else(|| "nurbs_surface: missing v_knots argument".to_string())?;
                    let ud_val = eval_named_arg(
                        "u_degree", kind, args, env, diagnostics,
                    )
                    .ok_or_else(|| "nurbs_surface: missing u_degree argument".to_string())?;
                    let vd_val = eval_named_arg(
                        "v_degree", kind, args, env, diagnostics,
                    )
                    .ok_or_else(|| "nurbs_surface: missing v_degree argument".to_string())?;

                    // Decode control_points: Value::List(rows) → Vec<Vec<[f64; 3]>>.
                    // Each pole is a POSITION in space, so every coordinate goes
                    // through the Contract C length gate (task 5745) — this arm
                    // is the SURFACE sibling of the variadic `nurbs` CURVE poles
                    // task 5658 gated, and it was the last decoded-value bypass.
                    let cp_rows = match cp_val {
                        reify_ir::Value::List(rows) => rows,
                        other => {
                            diagnostics.push(Diagnostic::error(format!(
                                "nurbs_surface: control_points must be a List of rows, got {:?}",
                                other
                            )));
                            return Err(
                                "nurbs_surface: control_points is not a List".to_string()
                            );
                        }
                    };
                    // Explicit LOOPS, not the nested `.map(…).collect()` adaptor
                    // pair this replaced, for two reasons. Mechanically, two lazy
                    // closures cannot cleanly reborrow the `&mut Vec<Diagnostic>`
                    // that `accept_length_point3` needs. Behaviourally — and this
                    // is the reason that matters — `collect::<Result<_,_>>()`
                    // SHORT-CIRCUITS on the first bad pole, which would report one
                    // coordinate per rebuild. A grid is written as one gesture, so
                    // a bare grid is usually bare in every cell; the loops are what
                    // deliver task 5743's every-member guarantee across the WHOLE
                    // grid, with the FIRST error returned (same precedence as
                    // `required_length_args`).
                    let mut control_points: Vec<Vec<[f64; 3]>> = Vec::with_capacity(cp_rows.len());
                    let mut cp_err: Option<String> = None;
                    for (ri, rv) in cp_rows.iter().enumerate() {
                        let reify_ir::Value::List(pts) = rv else {
                            // A malformed ROW is a structural failure, not a units
                            // one: it stops the read outright, exactly as before.
                            // `cp_err.unwrap_or_else` keeps FIRST-error-wins across
                            // BOTH kinds — a bare pole in an earlier row must not be
                            // masked by a malformed later row.
                            return Err(cp_err.unwrap_or_else(|| {
                                format!(
                                    "nurbs_surface: control_points row {} must be a List of \
                                     points, got {:?}",
                                    ri, rv
                                )
                            }));
                        };
                        let mut row_out: Vec<[f64; 3]> = Vec::with_capacity(pts.len());
                        for (ci, pt) in pts.iter().enumerate() {
                            match accept_length_point3(
                                pt,
                                [
                                    GridCoordName::x(ri, ci),
                                    GridCoordName::y(ri, ci),
                                    GridCoordName::z(ri, ci),
                                ],
                                kind,
                                |_| {
                                    format!(
                                        "nurbs_surface: control_points[{}][{}] must be \
                                         a Point3<Length>, got {:?}",
                                        ri, ci, pt
                                    )
                                },
                                diagnostics,
                            ) {
                                Ok(p) => row_out.push(p),
                                Err(e) => {
                                    // Continue rather than bail, so EVERY remaining
                                    // pole is still read and diagnosed. The filler
                                    // never escapes: `cp_err` is returned below,
                                    // before `control_points` is used for anything.
                                    row_out.push([0.0; 3]);
                                    if cp_err.is_none() {
                                        cp_err = Some(e);
                                    }
                                }
                            }
                        }
                        control_points.push(row_out);
                    }
                    if let Some(e) = cp_err {
                        return Err(e);
                    }

                    // Validate grid shape (non-empty + rectangular).
                    let n_u = control_points.len();
                    if n_u == 0 {
                        diagnostics.push(Diagnostic::error(
                            "nurbs_surface: control_points grid must be non-empty".to_string(),
                        ));
                        return Err(
                            "nurbs_surface: control_points grid has zero rows".to_string()
                        );
                    }
                    let n_v = control_points[0].len();
                    if n_v == 0 {
                        diagnostics.push(Diagnostic::error(
                            "nurbs_surface: control_points rows must be non-empty".to_string(),
                        ));
                        return Err(
                            "nurbs_surface: control_points grid has zero columns".to_string()
                        );
                    }
                    for (i, row) in control_points.iter().enumerate() {
                        if row.len() != n_v {
                            diagnostics.push(Diagnostic::error(format!(
                                "nurbs_surface: control_points row {} has {} points, expected \
                                 {} (grid must be rectangular)",
                                i,
                                row.len(),
                                n_v
                            )));
                            return Err(
                                "nurbs_surface: non-rectangular control_points".to_string()
                            );
                        }
                    }

                    // Decode weights: Value::List(rows) → Vec<Vec<f64>>.
                    //
                    // DELIBERATELY NOT LENGTH-GATED, and neither are the four reads
                    // that follow — each dimensionless for a stated reason, the
                    // same four `accept_variadic_length_args`' table already
                    // records for the `nurbs` CURVE poles, of which this arm is the
                    // SURFACE sibling:
                    //   - `weights`  — rational blending factors;
                    //   - `u_knots` / `v_knots` — parameter-space values;
                    //   - `u_degree` / `v_degree` — polynomial degrees, i.e. counts.
                    // None is a quantity in metres, so demanding a dimension of them
                    // would reject correct `.ri` code. They stay on the bare
                    // `as_f64` / `Value::Int` paths untouched by task 5745.
                    let w_rows = match w_val {
                        reify_ir::Value::List(rows) => rows,
                        other => {
                            diagnostics.push(Diagnostic::error(format!(
                                "nurbs_surface: weights must be a List of rows, got {:?}",
                                other
                            )));
                            return Err("nurbs_surface: weights is not a List".to_string());
                        }
                    };
                    let weights: Vec<Vec<f64>> = w_rows
                        .iter()
                        .enumerate()
                        .map(|(ri, rv)| -> Result<Vec<f64>, String> {
                            match rv {
                                reify_ir::Value::List(wts) => wts
                                    .iter()
                                    .enumerate()
                                    .map(|(ci, w)| {
                                        w.as_f64().filter(|v| v.is_finite()).ok_or_else(|| {
                                            format!(
                                                "nurbs_surface: weights[{}][{}] must be \
                                                 a finite scalar, got {:?}",
                                                ri, ci, w
                                            )
                                        })
                                    })
                                    .collect(),
                                other => Err(format!(
                                    "nurbs_surface: weights row {} must be a List, got {:?}",
                                    ri, other
                                )),
                            }
                        })
                        .collect::<Result<_, _>>()?;

                    // Validate weights shape matches control_points shape.
                    if weights.len() != n_u {
                        diagnostics.push(Diagnostic::error(format!(
                            "nurbs_surface: weights has {} rows, expected {} (must match \
                             control_points)",
                            weights.len(),
                            n_u
                        )));
                        return Err("nurbs_surface: weights row count mismatch".to_string());
                    }
                    for (i, row) in weights.iter().enumerate() {
                        if row.len() != n_v {
                            diagnostics.push(Diagnostic::error(format!(
                                "nurbs_surface: weights row {} has {} elements, expected {} \
                                 (must match control_points)",
                                i,
                                row.len(),
                                n_v
                            )));
                            return Err("nurbs_surface: weights shape mismatch".to_string());
                        }
                    }

                    // Decode u_knots: Value::List → Vec<f64>.
                    let u_knots: Vec<f64> = match uk_val {
                        reify_ir::Value::List(ks) => ks
                            .iter()
                            .enumerate()
                            .map(|(i, k)| {
                                k.as_f64().filter(|v| v.is_finite()).ok_or_else(|| {
                                    format!(
                                        "nurbs_surface: u_knots[{}] must be a finite scalar, \
                                         got {:?}",
                                        i, k
                                    )
                                })
                            })
                            .collect::<Result<_, _>>()?,
                        other => {
                            diagnostics.push(Diagnostic::error(format!(
                                "nurbs_surface: u_knots must be a List, got {:?}",
                                other
                            )));
                            return Err("nurbs_surface: u_knots is not a List".to_string());
                        }
                    };

                    // Decode v_knots: Value::List → Vec<f64>.
                    let v_knots: Vec<f64> = match vk_val {
                        reify_ir::Value::List(ks) => ks
                            .iter()
                            .enumerate()
                            .map(|(i, k)| {
                                k.as_f64().filter(|v| v.is_finite()).ok_or_else(|| {
                                    format!(
                                        "nurbs_surface: v_knots[{}] must be a finite scalar, \
                                         got {:?}",
                                        i, k
                                    )
                                })
                            })
                            .collect::<Result<_, _>>()?,
                        other => {
                            diagnostics.push(Diagnostic::error(format!(
                                "nurbs_surface: v_knots must be a List, got {:?}",
                                other
                            )));
                            return Err("nurbs_surface: v_knots is not a List".to_string());
                        }
                    };

                    // Decode u_degree: Value::Int (>= 1) → usize.
                    let u_degree = match ud_val {
                        reify_ir::Value::Int(d) if d >= 1 => d as usize,
                        reify_ir::Value::Int(d) => {
                            diagnostics.push(Diagnostic::error(format!(
                                "nurbs_surface: u_degree must be >= 1, got {}",
                                d
                            )));
                            return Err(format!("nurbs_surface: u_degree {} is invalid", d));
                        }
                        other => {
                            diagnostics.push(Diagnostic::error(
                                "nurbs_surface: u_degree must be an integer".to_string(),
                            ));
                            return Err(format!("nurbs_surface: u_degree is {:?}", other));
                        }
                    };

                    // Decode v_degree: Value::Int (>= 1) → usize.
                    let v_degree = match vd_val {
                        reify_ir::Value::Int(d) if d >= 1 => d as usize,
                        reify_ir::Value::Int(d) => {
                            diagnostics.push(Diagnostic::error(format!(
                                "nurbs_surface: v_degree must be >= 1, got {}",
                                d
                            )));
                            return Err(format!("nurbs_surface: v_degree {} is invalid", d));
                        }
                        other => {
                            diagnostics.push(Diagnostic::error(
                                "nurbs_surface: v_degree must be an integer".to_string(),
                            ));
                            return Err(format!("nurbs_surface: v_degree is {:?}", other));
                        }
                    };

                    Ok(reify_ir::GeometryOp::NurbsSurface {
                        control_points,
                        weights,
                        u_knots,
                        v_knots,
                        u_degree,
                        v_degree,
                    })
                }
            }
        }
        // isosurface(grid, iso?, adaptive?) → GeometryOp::Surface { grid,
        // iso_level, adaptive } — marching-cubes extraction from a Voxel-repr
        // grid operand. Both optional args default silently: iso_level=0.0
        // exactly, adaptive=false.
        //
        // `iso` is OPTIONAL-but-LENGTH-GATED (units-length λ, task 5755,
        // decision D12): ABSENT keeps the un-gated 0.0 default, PRESENT goes to
        // the shared Contract C chokepoint so a bare `5` is REJECTED rather than
        // read as 5 SI metres. `optional_length_value` is that shape, and owns
        // the rationale for keeping the two halves apart.
        CompiledGeometryOp::Isosurface { grid, args } => {
            let grid_id = resolve_geom_ref(grid, step_handles)?;

            let iso = lookup_named_arg_value("iso", args, env);
            let iso_level =
                match optional_length_value("iso", "isosurface", iso.as_ref(), diagnostics) {
                    Ok(present) => present.unwrap_or(0.0),
                    Err(e) => {
                        // A Bool in a LENGTH slot is the observable signature of
                        // the pre-existing positional-lowering quirk owned by
                        // live task #6313: optional args bind by POSITION, so a
                        // lone `isosurface(g, adaptive: true)` lands its `Bool`
                        // in `iso` and is rejected under a name the author never
                        // wrote. The rejection text is untouched —
                        // `length_arg_to_result` solely owns it (D9) — and this
                        // supplementary Info states what ARRIVED rather than
                        // what was typed, so it stays true for any spelling that
                        // reaches the slot.
                        if matches!(iso, Some(reify_ir::Value::Bool(_))) {
                            diagnostics.push(Diagnostic::info(
                                "isosurface: a Bool reached the `iso` slot — geometry \
                                 builtins currently bind arguments by POSITION, not by \
                                 label, so an `adaptive:` written without an isovalue \
                                 lands there; write the isovalue explicitly, e.g. \
                                 `isosurface(g, 0mm, true)` (#6313)"
                                    .to_string(),
                            ));
                        }
                        return Err(e);
                    }
                };

            // `adaptive` is a dimensionless `Bool` with no unit to get wrong, so
            // Contract C does not reach it and it keeps its pre-λ
            // warn-and-default-to-false behaviour (decision D12 gates `iso`
            // alone) — the asymmetry above is deliberate.
            let adaptive =
                match lookup_named_arg_value("adaptive", args, env) {
                    None => false,
                    Some(reify_ir::Value::Bool(b)) => b,
                    Some(_) => {
                        diagnostics.push(Diagnostic::warning(
                            "isosurface: 'adaptive' argument evaluated to a \
                             non-Bool value — defaulting to false"
                                .to_string(),
                        ));
                        false
                    }
                };

            Ok(reify_ir::GeometryOp::Surface {
                grid: grid_id,
                iso_level,
                adaptive,
            })
        }
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod dispatch_table_uniqueness;
