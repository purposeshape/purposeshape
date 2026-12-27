//! The modify family: `fillet`, `chamfer`, `chamfer_asymmetric`, `shell`,
//! `draft`, `thicken`, `thicken_asymmetric`, `zone_slab`, `offset_solid`,
//! `offset_surface` and `offset_curve`, each compiled by a `modify_*` fn that
//! [`compile_modify`]'s exhaustive match over `ModifyKind` dispatches to, plus
//! the curated-edge helpers the fillet, chamfer, shell and draft arms share.

use reify_core::Diagnostic;
use reify_ir::{GeometryHandleId, decode_direction};

use crate::op_env::OpEnv;
use crate::geometry_ops::args::positional::resolve_parent_geometry_handle_arg;
use crate::geometry_ops::args::named::{
    decode_plane, labelled, required_angle_value, required_length_value, required_length_values,
    required_resolved_arg, unresolved_arg_message,
};

/// Canonicalize sub-handle `kernel_handle` ids into the canonical edge/face
/// order: ascending `kernel_handle` id, deduplicated. The single
/// canonicalization used by every curated-selector eval arm of
/// `compile_geometry_op` — [`resolve_curated_edges_p2`] (Fillet, Chamfer,
/// ChamferAsymmetric), the 3-arg `shell_open` arm and the 4-arg curated `draft`
/// arm — so they never drift on ordering/dedup (task 3205 reviewer note).
/// Ascending id matches `extract_edges`' TopExp mint order, so a curated subset
/// lines up with the kernel's edge map.
fn canonical_subhandle_ids(
    ids: impl IntoIterator<Item = GeometryHandleId>,
) -> Vec<GeometryHandleId> {
    // `BTreeSet` gives dedup (by id) + ascending canonical order in a single
    // structure — `GeometryHandleId` is `Ord`.
    ids.into_iter()
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect()
}

/// Op-specific user-facing wording for the shared legacy-P2 curated-edge
/// resolver [`resolve_curated_edges_p2`]. The resolution POLICY is identical
/// across the three local-feature ops (Fillet, Chamfer, ChamferAsymmetric);
/// only the call-form strings in the diagnostics differ, so each eval arm
/// supplies its own labels while the logic lives in exactly one place.
#[derive(Clone, Copy)]
struct CuratedEdgeLabels {
    /// Full call signature, e.g. `"fillet(solid, edges, radius)"`. Names the
    /// call form in the reject-non-handle, empty-selection, and
    /// unresolved-selector diagnostics.
    call_form: &'static str,
    /// Bare verb for the "refusing to silently {verb} all edges" phrasing
    /// (`"fillet"` / `"chamfer"` — asymmetric chamfer also uses `"chamfer"`).
    verb: &'static str,
    /// Short op name: the prefix of the returned `Err` strings and the
    /// "at the point this {short} runs" phrasing.
    short: &'static str,
    /// User-actionable tail for the unresolved-selector `Err`: the all-edges
    /// escape hatch, when the op has one. `chamfer_asymmetric` has no 2-arg
    /// form, so its tail names the only remaining move — fix the selector.
    unresolved_hint: &'static str,
}

impl CuratedEdgeLabels {
    const FILLET: Self = Self {
        call_form: "fillet(solid, edges, radius)",
        verb: "fillet",
        short: "fillet",
        unresolved_hint: "Use 2-arg fillet(solid, radius) to fillet all edges instead.",
    };
    const CHAMFER: Self = Self {
        call_form: "chamfer(solid, edges, distance)",
        verb: "chamfer",
        short: "chamfer",
        unresolved_hint: "Use 2-arg chamfer(solid, distance) to chamfer all edges instead.",
    };
    const CHAMFER_ASYMMETRIC: Self = Self {
        call_form: "chamfer_asymmetric(solid, edges, d1, d2)",
        verb: "chamfer",
        short: "chamfer_asymmetric",
        unresolved_hint: "chamfer_asymmetric has no all-edges form, so the selector \
                          itself must be corrected.",
    };
}

/// Resolve a PRESENT (3-arg/4-arg) curated edge selector to canonical
/// `GeometryHandleId`s in the legacy-P2 eval arm (`compile_geometry_op`).
///
/// Single shared implementation behind the Fillet, Chamfer, and
/// ChamferAsymmetric eval arms — extracted (task 4185 reviewer note) so the
/// reject-non-handle policy, the [`canonical_subhandle_ids`] canonicalization,
/// the anti-zero-edges `EmptyEdgeSelection` guard, and the legacy-`Undef`
/// staging `Err` are defined ONCE and structurally cannot drift between the
/// three ops (they previously shared the logic only by copy-paste + comment).
///
/// Caller contract: `edges_val` is the ALREADY-evaluated selector value, and
/// the caller has already confirmed an `edges` arg was present (the absent =
/// all-edges back-compat path stays in the arm). Policy:
///   - `Value::List`: every element MUST be a `Value::GeometryHandle` — a
///     non-handle element is a hard `Err` (never a silent drop); the ids are deduped +
///     ascending-canonical via [`canonical_subhandle_ids`]. An EMPTY resolved
///     set pushes an `EmptyEdgeSelection` diagnostic and returns `Err`
///     (anti-zero-edges, task-3295 trap).
///   - any non-`List` value is the legacy-pipeline `Undef` state (the selector
///     resolves in P4, after this P2 arm): NOT an empty selection, so NO
///     `EmptyEdgeSelection`; returns a user-actionable `Err`.
///
/// Kernel-free, and makes no cross-solid membership check: the P2 arm cannot
/// compare an element against its parent solid because the parent solid handle
/// is not yet realized.
fn resolve_curated_edges_p2(
    edges_val: &reify_ir::Value,
    labels: CuratedEdgeLabels,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<Vec<GeometryHandleId>, String> {
    let elems = match edges_val {
        reify_ir::Value::List(elems) => elems,
        // The selector did not resolve to a List. This is NOT an empty
        // selection, so do NOT emit `EmptyEdgeSelection` (that would
        // false-positive whenever the value is simply `Undef`); return a
        // USER-ACTIONABLE `Err` and leave the cell Undef.
        //
        // Task 5208 rewording: curated selection IS reachable through the
        // production `.ri` pipeline now, so this `Err` is a genuine authoring
        // failure — THIS selector did not resolve — not a staging notice. The
        // message must therefore describe what went wrong and what to check,
        // never tell the designer to wait for a pending task.
        other => {
            return Err(format!(
                "{}: the edge selector did not resolve to a concrete edge list \
                 at the point this {} runs — check that it selects edges from a \
                 realized solid in scope. {} [edge selector evaluated to {:?}]",
                labels.call_form, labels.short, labels.unresolved_hint, other
            ));
        }
    };
    // Extract each sub-handle's kernel_handle, ERRORING on any element that is
    // NOT a Geometry sub-handle so a partially-malformed selector (some handles,
    // some non-handles) surfaces an error rather than silently operating on only
    // the surviving subset (the latent trap the task-3205 reviewer flagged: a
    // `filter_map` here would drop the bad elements and only an ALL-dropped list
    // would trip EmptyEdgeSelection).
    let mut raw_ids: Vec<GeometryHandleId> = Vec::with_capacity(elems.len());
    for (i, e) in elems.iter().enumerate() {
        match e {
            reify_ir::Value::GeometryHandle { kernel_handle, .. } => {
                let Some(kh) = *kernel_handle else {
                    return Err(format!(
                        "{}: edge selector element [{}] is a symbolic (unrealized) handle \
                         — edge selection requires a realized geometry handle",
                        labels.call_form, i
                    ));
                };
                raw_ids.push(kh);
            }
            other => {
                return Err(format!(
                    "{}: edge selector element [{}] is not a Geometry sub-handle \
                     (got {:?}) — the edge selector must be a List of edge handles",
                    labels.call_form, i, other
                ));
            }
        }
    }
    let resolved = canonical_subhandle_ids(raw_ids);
    // ANTI-ZERO-EDGES: a present selector that resolves to ZERO edges must NEVER
    // silently fall through to the all-edges path (the task-3295 fake-done trap).
    // Emit a blocking E_EMPTY_SELECTION and return Err.
    if resolved.is_empty() {
        diagnostics.push(
            Diagnostic::error(format!(
                "{}: edge selector resolved to zero edges — refusing to silently {} all edges",
                labels.call_form, labels.verb
            ))
            .with_code(reify_core::DiagnosticCode::EmptyEdgeSelection),
        );
        return Err(format!(
            "{}: edge selector resolved to zero edges",
            labels.short
        ));
    }
    Ok(resolved)
}

fn modify_fillet(
    kind: &reify_compiler::ModifyKind,
    target_id: GeometryHandleId,
    args: &[(String, reify_ir::CompiledExpr)],
    env: &OpEnv<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<reify_ir::GeometryOp, String> {
    // R7 LENGTH chokepoint (task 5744, units-length γ; PRD
    // `docs/prds/v0_6/units-length-gate-completion.md` §6 boundary row 4). A
    // bare `fillet(solid, 1)` asked for a 1-METRE blend and surfaced only as a
    // span-less `BRepFilletAPI_MakeFillet failed`; this rejects it by name.
    let radius = required_length_value(
        "radius",
        kind,
        args,
        env,
        diagnostics,
    )?;
    let edges_expr = args.iter().find(|(n, _)| n == "edges").map(|(_, e)| e);
    match edges_expr {
        None => Ok(reify_ir::GeometryOp::Fillet {
            target: target_id,
            edges: vec![],
            radius,
        }),
        Some(expr) => {
            let edges_val = env.eval(expr);
            let edges = resolve_curated_edges_p2(
                &edges_val,
                CuratedEdgeLabels::FILLET,
                diagnostics,
            )?;
            Ok(reify_ir::GeometryOp::Fillet {
                target: target_id,
                edges,
                radius,
            })
        }
    }
}

fn modify_chamfer(
    kind: &reify_compiler::ModifyKind,
    target_id: GeometryHandleId,
    args: &[(String, reify_ir::CompiledExpr)],
    env: &OpEnv<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<reify_ir::GeometryOp, String> {
    // R7 LENGTH chokepoint (task 5744, units-length γ). Gated BEFORE the
    // `edges` handling below, so the curated-edge zero-selector guard is
    // reached only by a call whose magnitude already type-checked.
    let distance = required_length_value(
        "distance",
        kind,
        args,
        env,
        diagnostics,
    )?;
    let edges_expr = args.iter().find(|(n, _)| n == "edges").map(|(_, e)| e);
    match edges_expr {
        None => Ok(reify_ir::GeometryOp::Chamfer {
            target: target_id,
            edges: vec![],
            distance,
        }),
        Some(expr) => {
            let edges_val = env.eval(expr);
            let edges = resolve_curated_edges_p2(
                &edges_val,
                CuratedEdgeLabels::CHAMFER,
                diagnostics,
            )?;
            Ok(reify_ir::GeometryOp::Chamfer {
                target: target_id,
                edges,
                distance,
            })
        }
    }
}

fn modify_chamfer_asymmetric(
    kind: &reify_compiler::ModifyKind,
    target_id: GeometryHandleId,
    args: &[(String, reify_ir::CompiledExpr)],
    env: &OpEnv<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<reify_ir::GeometryOp, String> {
    // R7 LENGTH chokepoint (task 5744, units-length γ). ONE group read, not
    // two `?`-chained single-slot calls: a bare `d1`/`d2` pair is written as
    // one gesture, so both must be diagnosed in the SAME build.
    let [d1, d2] = required_length_values(
        ["d1", "d2"],
        kind,
        args,
        env,
        diagnostics,
    )?;
    let edges_expr = args.iter().find(|(n, _)| n == "edges").map(|(_, e)| e);
    match edges_expr {
        None => Ok(reify_ir::GeometryOp::ChamferAsymmetric {
            target: target_id,
            edges: vec![],
            d1,
            d2,
        }),
        Some(expr) => {
            let edges_val = env.eval(expr);
            let edges = resolve_curated_edges_p2(
                &edges_val,
                CuratedEdgeLabels::CHAMFER_ASYMMETRIC,
                diagnostics,
            )?;
            Ok(reify_ir::GeometryOp::ChamferAsymmetric {
                target: target_id,
                edges,
                d1,
                d2,
            })
        }
    }
}

fn modify_shell(
    kind: &reify_compiler::ModifyKind,
    target_id: GeometryHandleId,
    args: &[(String, reify_ir::CompiledExpr)],
    env: &OpEnv<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<reify_ir::GeometryOp, String> {
    // R7 LENGTH chokepoint (task 5744, units-length γ). Gated BEFORE the
    // `open_faces` handling below.
    let thickness = required_length_value(
        "thickness",
        kind,
        args,
        env,
        diagnostics,
    )?;
    let open_faces_expr =
        args.iter().find(|(n, _)| n == "open_faces").map(|(_, e)| e);
    if let Some(expr) = open_faces_expr {
        let faces_val = env.eval(expr);
        match &faces_val {
            reify_ir::Value::List(elems) => {
                let mut raw_ids: Vec<GeometryHandleId> =
                    Vec::with_capacity(elems.len());
                for (i, e) in elems.iter().enumerate() {
                    match e {
                        reify_ir::Value::GeometryHandle {
                            kernel_handle,
                            ..
                        } => {
                            let Some(kh) = *kernel_handle else {
                                return Err(format!(
                                    "shell_open(solid, thickness, open_faces): \
                                     face selector element [{}] is a symbolic \
                                     (unrealized) handle — face selection \
                                     requires a realized geometry handle",
                                    i
                                ));
                            };
                            raw_ids.push(kh);
                        }
                        other => {
                            return Err(format!(
                                "shell_open(solid, thickness, open_faces): \
                                 face selector element [{}] is not a Geometry \
                                 sub-handle (got {:?}) — the open_faces \
                                 selector must be a List of face handles",
                                i, other
                            ));
                        }
                    }
                }
                let resolved = canonical_subhandle_ids(raw_ids);
                if resolved.is_empty() {
                    diagnostics.push(
                        Diagnostic::error(
                            "shell_open(solid, thickness, open_faces): \
                             face selector resolved to zero faces — \
                             refusing to silently shell all faces",
                        )
                        .with_code(
                            reify_core::DiagnosticCode::EmptyEdgeSelection,
                        ),
                    );
                    return Err(
                        "shell_open: face selector resolved to zero faces"
                            .to_string(),
                    );
                }
                return Ok(reify_ir::GeometryOp::Shell {
                    target: target_id,
                    thickness,
                    faces_to_remove: vec![],
                    open_face_handles: resolved,
                });
            }
            other => {
                return Err(format!(
                    "shell_open(solid, thickness, open_faces): the face \
                     selector did not resolve to a concrete face list at the \
                     point this shell_open runs — check that it selects faces \
                     from a realized solid in scope. Use numeric \
                     shell(solid, thickness, face_N) to remove specific \
                     faces by index instead. \
                     [face selector evaluated to {:?}]",
                    other
                ));
            }
        }
    }
    let mut faces_to_remove: Vec<usize> = Vec::new();
    for (name, expr) in args.iter().filter(|(n, _)| n.starts_with("face_")) {
        let val = env.eval(expr);
        match val.as_f64() {
            None => {
                diagnostics.push(Diagnostic::warning(format!(
                    "Shell face index '{}' is non-numeric — skipped",
                    name
                )));
            }
            Some(f) if !f.is_finite() => {
                diagnostics.push(Diagnostic::warning(format!(
                    "Shell face index '{}' is non-finite ({}) — skipped",
                    name, f
                )));
            }
            Some(f) if f < 0.0 => {
                diagnostics.push(Diagnostic::warning(format!(
                    "Shell face index '{}' is negative ({}) — skipped",
                    name, f
                )));
            }
            Some(f) if f != f.floor() => {
                diagnostics.push(Diagnostic::warning(format!(
                    "Shell face index '{}' is not an integer ({}) — skipped",
                    name, f
                )));
            }
            Some(f) if f > 1_000_000.0 => {
                diagnostics.push(Diagnostic::warning(format!(
                    "Shell face index '{}' exceeds upper bound of 1000000 ({}) — skipped",
                    name, f
                )));
            }
            Some(f) => {
                faces_to_remove.push(f as usize);
            }
        }
    }
    Ok(reify_ir::GeometryOp::Shell {
        target: target_id,
        thickness,
        faces_to_remove,
        open_face_handles: vec![],
    })
}

fn modify_draft(
    kind: &reify_compiler::ModifyKind,
    target_id: GeometryHandleId,
    args: &[(String, reify_ir::CompiledExpr)],
    env: &OpEnv<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<reify_ir::GeometryOp, String> {
    // One angle read covers both arities. Both reads come before either `?`,
    // and the plane is unwrapped first: every angle failure but Undef pushes
    // its own diagnostic, while an Undef, non-Plane or non-Direction plane is
    // reported only through the returned Err.
    let angle = required_angle_value(
        "angle",
        kind,
        args,
        env,
        diagnostics,
    );
    let plane = required_resolved_arg("plane", kind, args, env, diagnostics)
        .and_then(|plane_val| decode_plane(&plane_val, kind, diagnostics));
    let (plane_origin, plane_normal) = plane?;
    let angle = angle?;
    let faces_expr = args.iter().find(|(n, _)| n == "faces").map(|(_, e)| e);
    match faces_expr {
        None => Ok(reify_ir::GeometryOp::Draft {
            target: target_id,
            faces: vec![],
            angle,
            plane_origin,
            plane_normal,
        }),
        Some(expr) => {
            let faces_val = env.eval(expr);
            match &faces_val {
                reify_ir::Value::List(elems) => {
                    let mut raw_ids: Vec<GeometryHandleId> =
                        Vec::with_capacity(elems.len());
                    for (i, e) in elems.iter().enumerate() {
                        match e {
                            reify_ir::Value::GeometryHandle {
                                kernel_handle,
                                ..
                            } => {
                                let Some(kh) = *kernel_handle else {
                                    return Err(format!(
                                        "draft(solid, faces, angle, neutral_plane): \
                                         face selector element [{}] is a symbolic \
                                         (unrealized) handle — face selection \
                                         requires a realized geometry handle",
                                        i
                                    ));
                                };
                                raw_ids.push(kh);
                            }
                            other => {
                                return Err(format!(
                                    "draft(solid, faces, angle, neutral_plane): \
                                     face selector element [{}] is not a Geometry \
                                     sub-handle (got {:?}) — the face selector \
                                     must be a List of face handles",
                                    i, other
                                ));
                            }
                        }
                    }
                    let resolved = canonical_subhandle_ids(raw_ids);
                    if resolved.is_empty() {
                        diagnostics.push(
                            Diagnostic::error(
                                "draft(solid, faces, angle, neutral_plane): \
                                 face selector resolved to zero faces — refusing \
                                 to silently draft all faces",
                            )
                            .with_code(
                                reify_core::DiagnosticCode::EmptyEdgeSelection,
                            ),
                        );
                        return Err("draft: face selector resolved to zero faces"
                            .to_string());
                    }
                    Ok(reify_ir::GeometryOp::Draft {
                        target: target_id,
                        faces: resolved,
                        angle,
                        plane_origin,
                        plane_normal,
                    })
                }
                other => Err(format!(
                    "draft(solid, faces, angle, neutral_plane): the face \
                     selector did not resolve to a concrete face list at the \
                     point this draft runs — check that it selects faces from \
                     a realized solid in scope. Use 3-arg \
                     draft(solid, angle, neutral_plane) to draft all \
                     faces instead. \
                     [face selector evaluated to {:?}]",
                    other
                )),
            }
        }
    }
}

fn modify_thicken(
    kind: &reify_compiler::ModifyKind,
    target_id: GeometryHandleId,
    args: &[(String, reify_ir::CompiledExpr)],
    env: &OpEnv<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<reify_ir::GeometryOp, String> {
    // R7 LENGTH chokepoint (task 5744, units-length γ).
    let offset = required_length_value(
        "offset",
        kind,
        args,
        env,
        diagnostics,
    )?;
    Ok(reify_ir::GeometryOp::Thicken {
        target: target_id,
        offset,
    })
}

fn modify_thicken_asymmetric(
    kind: &reify_compiler::ModifyKind,
    target_id: GeometryHandleId,
    args: &[(String, reify_ir::CompiledExpr)],
    env: &OpEnv<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<reify_ir::GeometryOp, String> {
    // R7 LENGTH chokepoint (task 5744, units-length gamma). ONE group read, not
    // two `?`-chained single-slot calls: a bare `above`/`below` pair is written
    // as one gesture, so both must be diagnosed in the SAME build (mirrors
    // `modify_chamfer_asymmetric`'s `d1`/`d2` group read).
    let [above, below] =
        required_length_values(["above", "below"], kind, args, env, diagnostics)?;
    Ok(reify_ir::GeometryOp::ThickenAsymmetric {
        target: target_id,
        above,
        below,
    })
}

fn modify_zone_slab(
    kind: &reify_compiler::ModifyKind,
    target_id: GeometryHandleId,
    args: &[(String, reify_ir::CompiledExpr)],
    env: &OpEnv<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<reify_ir::GeometryOp, String> {
    // R7 LENGTH chokepoint (task 5744, units-length γ).
    let width = required_length_value(
        "width",
        kind,
        args,
        env,
        diagnostics,
    )?;
    Ok(reify_ir::GeometryOp::ZoneSlab {
        target: target_id,
        width,
    })
}

/// Shared shape for 2-arg modify ops of the form `op(target, distance)`:
/// read the single `distance` argument through the R7 LENGTH chokepoint
/// (task 5744, units-length γ) and hand it to `build` to construct the
/// resulting `GeometryOp`. `modify_offset_solid` and `modify_offset_surface`
/// are identical apart from the constructed variant, so they delegate here
/// instead of duplicating the gated-read boilerplate.
#[allow(clippy::too_many_arguments)]
fn modify_offset_distance(
    kind: &reify_compiler::ModifyKind,
    target_id: GeometryHandleId,
    args: &[(String, reify_ir::CompiledExpr)],
    env: &OpEnv<'_>,
    diagnostics: &mut Vec<Diagnostic>,
    build: fn(GeometryHandleId, reify_ir::Value) -> reify_ir::GeometryOp,
) -> Result<reify_ir::GeometryOp, String> {
    let distance = required_length_value(
        "distance",
        kind,
        args,
        env,
        diagnostics,
    )?;
    Ok(build(target_id, distance))
}

fn modify_offset_solid(
    kind: &reify_compiler::ModifyKind,
    target_id: GeometryHandleId,
    args: &[(String, reify_ir::CompiledExpr)],
    env: &OpEnv<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<reify_ir::GeometryOp, String> {
    modify_offset_distance(
        kind, target_id, args, env, diagnostics,
        |target, distance| reify_ir::GeometryOp::OffsetSolid { target, distance },
    )
}

fn modify_offset_surface(
    kind: &reify_compiler::ModifyKind,
    target_id: GeometryHandleId,
    args: &[(String, reify_ir::CompiledExpr)],
    env: &OpEnv<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<reify_ir::GeometryOp, String> {
    modify_offset_distance(
        kind, target_id, args, env, diagnostics,
        |target, distance| reify_ir::GeometryOp::OffsetSurface { target, distance },
    )
}

fn modify_offset_curve(
    kind: &reify_compiler::ModifyKind,
    target_id: GeometryHandleId,
    args: &[(String, reify_ir::CompiledExpr)],
    env: &OpEnv<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<reify_ir::GeometryOp, String> {
    // R7 LENGTH chokepoint (task 5744, units-length γ). Gated BEFORE the
    // `third` handling below.
    let distance = required_length_value(
        "distance",
        kind,
        args,
        env,
        diagnostics,
    )?;
    let third_expr = args.iter().find(|(n, _)| n == "third").map(|(_, e)| e);
    let (reference, direction) = match third_expr {
        None => (None, None),
        Some(expr) => {
            if let Some((_, _, kernel_handle)) =
                resolve_parent_geometry_handle_arg(expr, env.values)
            {
                (Some(kernel_handle), None)
            } else {
                let v = env.eval(expr);
                if matches!(v, reify_ir::Value::Undef) {
                    return Err(unresolved_arg_message("third", kind));
                }
                if matches!(
                    v,
                    reify_ir::Value::GeometryHandle {
                        kernel_handle: None,
                        ..
                    }
                ) {
                    return Err(labelled(
                        kind,
                        "reference Surface (3rd argument) is not realized",
                    ));
                }
                let unit = decode_direction(&v).map_err(|e| {
                    labelled(
                        kind,
                        format_args!(
                            "3rd argument is neither a reference Surface nor a Direction: {e}"
                        ),
                    )
                })?;
                (None, Some(unit.components()))
            }
        }
    };
    Ok(reify_ir::GeometryOp::OffsetCurve {
        target: target_id,
        distance,
        reference,
        direction,
    })
}

/// Compile a modify op: one exhaustive match over `ModifyKind` (no `_` arm), so a new
/// variant is a compile error here until it is routed to its compile fn.
/// A catch-all arm fails clippy: `wildcard_enum_match_arm` catches one standing in for two
/// or more variants, and `match_wildcard_for_single_variants` catches one standing in for one.
#[deny(
    clippy::wildcard_enum_match_arm,
    clippy::match_wildcard_for_single_variants
)]
pub(super) fn compile_modify(
    kind: &reify_compiler::ModifyKind,
    target_id: GeometryHandleId,
    args: &[(String, reify_ir::CompiledExpr)],
    env: &OpEnv<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<reify_ir::GeometryOp, String> {
    use reify_compiler::ModifyKind;
    match kind {
        ModifyKind::Fillet => modify_fillet(kind, target_id, args, env, diagnostics),
        ModifyKind::Chamfer => modify_chamfer(kind, target_id, args, env, diagnostics),
        ModifyKind::ChamferAsymmetric => {
            modify_chamfer_asymmetric(kind, target_id, args, env, diagnostics)
        }
        ModifyKind::Shell => modify_shell(kind, target_id, args, env, diagnostics),
        ModifyKind::Draft => modify_draft(kind, target_id, args, env, diagnostics),
        ModifyKind::Thicken => modify_thicken(kind, target_id, args, env, diagnostics),
        ModifyKind::ThickenAsymmetric => {
            modify_thicken_asymmetric(kind, target_id, args, env, diagnostics)
        }
        ModifyKind::ZoneSlab => modify_zone_slab(kind, target_id, args, env, diagnostics),
        ModifyKind::OffsetSolid => modify_offset_solid(kind, target_id, args, env, diagnostics),
        ModifyKind::OffsetSurface => modify_offset_surface(kind, target_id, args, env, diagnostics),
        ModifyKind::OffsetCurve => modify_offset_curve(kind, target_id, args, env, diagnostics),
    }
}
