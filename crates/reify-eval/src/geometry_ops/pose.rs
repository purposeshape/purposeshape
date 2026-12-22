//! Sub-placement poses (selector-resolution-factoring β, task 8748).
//!
//! Evaluates a sub's `at` pose to a `Value::Transform`, builds frames from
//! kernel face/edge queries, decomposes and composes transforms into the raw
//! arrays a `GeometryOp` carries, and diagnoses a pose composition that
//! fails.

use reify_core::Diagnostic;
use reify_ir::{GeometryHandleId, ValueMap};

use crate::op_env::OpEnv;

use super::args::named::accept_length_point3;

/// Sub-shape kind that the kernel-aware `@face` / `@edge` dispatch path
/// is willing to accept — a strict subset of `reify_core::ty::SelectorKind`
/// with `Point` excluded by construction.
///
/// Layer 1 (`eval_expr`) resolves `@point` selectors directly from
/// literal coordinates and never reaches this module; Layer 2's
/// `try_eval_ad_hoc_selector` converts the incoming `SelectorKind` via
/// `FrameSubShapeKind::from_selector_kind` and `?`-propagates `None` for
/// `SelectorKind::Point`, so every downstream `match` in this module
/// only needs to handle `Face` and `Edge`. Replaces three previous
/// `unreachable!("Point arm ...")` arms with compile-time exhaustiveness.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum FrameSubShapeKind {
    Face,
    Edge,
}

impl FrameSubShapeKind {
    /// Narrow a `SelectorKind` to a kernel-aware sub-shape kind.
    /// Returns `None` for `SelectorKind::Point` so the caller can `?`-
    /// propagate the early-return-None invariant established by Layer-1.
    pub(super) fn from_selector_kind(k: &reify_ir::SelectorKind) -> Option<Self> {
        match k {
            reify_ir::SelectorKind::Face => Some(FrameSubShapeKind::Face),
            reify_ir::SelectorKind::Edge => Some(FrameSubShapeKind::Edge),
            reify_ir::SelectorKind::Point => None,
        }
    }
}

/// Query the kernel for centroid and normal/tangent of `target_id`, then
/// construct a `Value::Frame { origin, basis }`.
///
/// The `sub_shape_kind` parameter selects the kernel query:
/// - `FrameSubShapeKind::Face` → `GeometryQuery::FaceNormal` (face normal maps
///   to the frame's **+Z** axis — standard CAD convention for planar features).
/// - `FrameSubShapeKind::Edge` → `GeometryQuery::EdgeTangent` (edge tangent
///   maps to the frame's **+Z** axis; downstream consumers that expect the
///   tangent along **+X** should apply a 90° R_Y pre-rotation).
///
/// `FrameSubShapeKind` excludes `Point` by construction, so this function
/// never needs to handle the Point case — the type system enforces the
/// invariant that was previously guarded by `unreachable!()` arms.
///
/// On centroid failure: push a Warning and return `Some(Value::Undef)`.
/// On normal/tangent failure: push a Warning and use identity basis, so the
/// Frame still has a meaningful origin.
pub(super) fn construct_frame_from_kernel(
    target_id: GeometryHandleId,
    sub_shape_kind: FrameSubShapeKind,
    kernel: &mut dyn reify_ir::GeometryKernel,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<reify_ir::Value> {
    // ── Origin via Centroid ───────────────────────────────────────────────
    // `GeometryQuery::Centroid` is unified — works for faces, edges, AND solids.
    let origin = match kernel.query(&reify_ir::GeometryQuery::Centroid(target_id)) {
        Ok(value) => match crate::topology_selectors::parse_xyz_value(&value, "Centroid") {
            Ok([x, y, z]) => reify_ir::Value::Point(vec![
                reify_ir::Value::length(x),
                reify_ir::Value::length(y),
                reify_ir::Value::length(z),
            ]),
            Err(err) => {
                diagnostics.push(Diagnostic::warning(format!(
                    "@face/@edge centroid parse failed: {err}; cell left as Undef"
                )));
                return Some(reify_ir::Value::Undef);
            }
        },
        Err(err) => {
            diagnostics.push(Diagnostic::warning(format!(
                "@face/@edge centroid query failed: {err}; cell left as Undef"
            )));
            return Some(reify_ir::Value::Undef);
        }
    };

    // ── Basis via FaceNormal (face) or EdgeTangent (edge) ─────────────────
    // Exhaustive over Face/Edge — Point is excluded by the FrameSubShapeKind
    // type, so no unreachable!() arm is needed here.
    let basis_query = match sub_shape_kind {
        FrameSubShapeKind::Face => reify_ir::GeometryQuery::FaceNormal(target_id),
        FrameSubShapeKind::Edge => reify_ir::GeometryQuery::EdgeTangent(target_id),
    };
    let query_label = match sub_shape_kind {
        FrameSubShapeKind::Face => "FaceNormal",
        FrameSubShapeKind::Edge => "EdgeTangent",
    };

    let basis = match kernel.query(&basis_query) {
        Ok(value) => {
            match crate::topology_selectors::parse_xyz_value(&value, query_label) {
                Ok([nx, ny, nz]) => quaternion_from_z_to_axis(nx, ny, nz),
                Err(err) => {
                    diagnostics.push(Diagnostic::warning(format!(
                        "@face/@edge {query_label} parse failed: {err}; using identity basis"
                    )));
                    // Degrade gracefully: return a Frame with correct origin, identity basis.
                    reify_ir::Value::Orientation {
                        w: 1.0,
                        x: 0.0,
                        y: 0.0,
                        z: 0.0,
                    }
                }
            }
        }
        Err(err) => {
            diagnostics.push(Diagnostic::warning(format!(
                "@face/@edge {query_label} query failed: {err}; using identity basis"
            )));
            // Degrade gracefully: origin was obtained, identity basis.
            reify_ir::Value::Orientation {
                w: 1.0,
                x: 0.0,
                y: 0.0,
                z: 0.0,
            }
        }
    };

    Some(reify_ir::Value::Frame {
        origin: Box::new(origin),
        basis: Box::new(basis),
    })
}

/// Compute the shortest-arc unit quaternion that rotates the +Z axis `(0, 0, 1)`
/// to the given (approximately unit) axis vector `(nx, ny, nz)`.
///
/// Formula: for unit vectors `a` and `b`,
///   `q_unnorm = (1 + dot(a,b),  cross(a,b))`
/// where `a = +Z = (0,0,1)`, so:
///   `dot(+Z, b) = nz`
///   `cross(+Z, b) = (-ny, nx, 0)`
///   `q_unnorm = (1 + nz, -ny, nx, 0)`
///
/// Special case: `b ≈ -Z` makes `q_unnorm ≈ (0,0,0,0)` — degenerate.
/// Fall back to a 180° rotation around the +X axis.
///
/// **Numerical note:** for an approximately unit input, `len_sq = (1 + nz)² + nx² + ny²`.
/// Since `nx² + ny² = 1 − nz² = (1 − nz)(1 + nz)`, this simplifies to
///   `len_sq = 2·(1 + nz)`.
/// So `len_sq < 1e-12` fires for `nz < −1 + 5e-13` — roughly half a femto-unit from
/// `−Z`. The margin is intentional: it is well above the rounding noise accumulated
/// by the multiply-and-add chain that produces `len_sq`, yet small enough that the
/// fallback only activates for genuinely degenerate inputs. **Do not tighten the
/// threshold further**: reducing it below ~`1e-13` would shrink the safety margin
/// into f64 rounding noise and allow near-degenerate inputs to produce NaN-carrying
/// quaternions.
fn quaternion_from_z_to_axis(nx: f64, ny: f64, nz: f64) -> reify_ir::Value {
    let w_unnorm = 1.0 + nz;
    // Use `0.0 - ny` instead of `-ny` to avoid producing -0.0 when ny = 0.0.
    // In IEEE 754, `0.0 - 0.0 = +0.0` (round-to-nearest), whereas the unary
    // negation `-0.0 = -0.0`.  The bit-exact `PartialEq` on `Value::Orientation`
    // would treat -0.0 and +0.0 as unequal, causing spurious test failures when
    // the input has a zero component.
    let x_unnorm = 0.0 - ny;
    let y_unnorm = nx;
    // z component of cross(+Z, b) is always 0.

    let len_sq = w_unnorm * w_unnorm + x_unnorm * x_unnorm + y_unnorm * y_unnorm;

    if len_sq < 1e-12 {
        // (nx, ny, nz) ≈ -Z: degenerate case. Rotate 180° around +X.
        return reify_ir::Value::Orientation {
            w: 0.0,
            x: 1.0,
            y: 0.0,
            z: 0.0,
        };
    }

    let len = len_sq.sqrt();
    reify_ir::Value::Orientation {
        w: w_unnorm / len,
        x: x_unnorm / len,
        y: y_unnorm / len,
        z: 0.0,
    }
}

/// Evaluate an `at <pose>` sub-component placement expression into a rigid
/// child→parent [`reify_ir::Value::Transform`].
///
/// # Convention (resolves PRD §11 Q1)
///
/// A `Transform { rotation: Q, translation: t }` maps a child-local point `p`
/// to parent-space via `Q·p + t`.  Carrying the child's identity origin-frame
/// onto target `Frame { origin: o, basis: R }` (target in parent coords) forces:
///
/// - child-origin 0 → o  ⇒  t = o (origin components copied as-is, dimension preserved)
/// - child-axes   I → R  ⇒  Q = R (basis copied; no normalization — frame3 guarantees unit basis)
///
/// Hence `Frame { origin: o, basis: R }` → `Transform { rotation: R, translation: o_as_vector }`.
///
/// | `pose` result                       | outcome                                               |
/// |-------------------------------------|-------------------------------------------------------|
/// | `None`                              | identity (Orientation(1,0,0,0), Vector[len 0,0,0])    |
/// | `Some(_)` → `Value::Transform`      | pass through unchanged                                |
/// | `Some(_)` → `Value::Frame`          | lowered per the convention above                      |
/// | anything else (incl. `Value::Undef`)| one `Diagnostic::error`; returns `Value::Undef`       |
pub(super) fn eval_sub_pose(
    pose: Option<&reify_ir::CompiledExpr>,
    env: &OpEnv<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) -> reify_ir::Value {
    let Some(expr) = pose else {
        return identity_pose_transform();
    };

    let value = env.eval(expr);
    match value {
        reify_ir::Value::Transform { .. } => value,
        reify_ir::Value::Frame { origin, basis } => {
            frame_to_pose_transform(*origin, *basis, diagnostics)
        }
        _ => {
            // This arm includes Value::Undef (expression evaluation failed upstream).
            // We emit one error here intentionally: it gives the caller a call-site
            // anchor showing *where* the failed pose affected sub-component placement,
            // complementing whatever diagnostic the upstream expression already emitted.
            // This behavior is pinned by `eval_sub_pose_undef_expr_returns_undef_with_diagnostic`.
            diagnostics.push(Diagnostic::error(
                "`at` pose expression must evaluate to a Transform or Frame",
            ));
            reify_ir::Value::Undef
        }
    }
}

/// The identity child→parent [`reify_ir::Value::Transform`] — `Orientation(1,0,0,0)`
/// + zero-LENGTH `Vector` translation.
///
/// Shared by [`eval_sub_pose`]'s `None` arm (a sub with no `at` clause),
/// [`eval_auto_sub_pose`]'s fallback (an `at auto` sub with no solved Frame), and
/// [`fold_pose_chain`]'s seed — so `compose_pose_chain(&[])` returns exactly this
/// value rather than a second hand-written copy of it (task 6099 amendment).
fn identity_pose_transform() -> reify_ir::Value {
    reify_ir::Value::Transform {
        rotation: Box::new(reify_ir::Value::Orientation {
            w: 1.0,
            x: 0.0,
            y: 0.0,
            z: 0.0,
        }),
        translation: Box::new(reify_ir::Value::Vector(vec![
            reify_ir::Value::length(0.0),
            reify_ir::Value::length(0.0),
            reify_ir::Value::length(0.0),
        ])),
    }
}

/// Lower a [`reify_ir::Value::Frame`] `{ origin, basis }` to a child→parent
/// [`reify_ir::Value::Transform`] per the §11-Q1 convention (origin → translation,
/// basis → rotation; see [`eval_sub_pose`]).
///
/// The single source of truth for the Frame→Transform lowering, shared by
/// [`eval_sub_pose`] (a concrete `at <frame>` pose) and [`eval_auto_sub_pose`]
/// (geometric-relations ζ's solver-written `at auto` pose). A malformed Frame —
/// non-`Point` origin, wrong arity, non-LENGTH / non-finite component, or
/// non-`Orientation` basis — pushes one `Diagnostic::error` and returns
/// `Value::Undef` (the established `eval_sub_pose` contract its unit tests pin).
fn frame_to_pose_transform(
    origin: reify_ir::Value,
    basis: reify_ir::Value,
    diagnostics: &mut Vec<Diagnostic>,
) -> reify_ir::Value {
    let components = match origin {
        reify_ir::Value::Point(c) => c,
        other => {
            diagnostics.push(Diagnostic::error(format!(
                "`at` pose Frame origin must be a Point; got {:?}",
                other
            )));
            return reify_ir::Value::Undef;
        }
    };
    if components.len() != 3
        || !components.iter().all(|c| {
            if let reify_ir::Value::Scalar {
                si_value,
                dimension,
            } = c
            {
                *dimension == reify_core::DimensionVector::LENGTH && si_value.is_finite()
            } else {
                false
            }
        })
    {
        diagnostics.push(Diagnostic::error(
            "`at` pose Frame origin must be a 3-component LENGTH-dimensioned Point with finite coordinates",
        ));
        return reify_ir::Value::Undef;
    }
    if !matches!(basis, reify_ir::Value::Orientation { .. }) {
        diagnostics.push(Diagnostic::error(
            // The check is structural: Value::Orientation variant only.
            // frame3 guarantees unit basis; non-unit quaternions arriving
            // via other construction paths are caught by downstream
            // Transform composition rather than here (keeps lowering exact).
            "`at` pose Frame basis must be a Value::Orientation",
        ));
        return reify_ir::Value::Undef;
    }
    reify_ir::Value::Transform {
        rotation: Box::new(basis),
        translation: Box::new(reify_ir::Value::Vector(components)),
    }
}

/// Evaluate an `at auto` sub-component's placement (geometric-relations ζ, task 4386).
///
/// The per-scope relate-solve (ζ step-18, run in the build pass) writes each `at
/// auto` sub's solved 6-DOF assembly `Frame` into the value map under
/// [`crate::relate_solve::auto_pose_cell`]`(scope, sub)`. This is the surfacing
/// walk's auto arm: it reads that Frame back and lowers it to a child→parent
/// [`reify_ir::Value::Transform`] via [`frame_to_pose_transform`] (the SAME
/// convention as a concrete `at <frame>` pose), so the existing
/// `compose_pose_chain`→`GeometryOp::ApplyTransform` placement (task 3901) seats
/// the sub unchanged.
///
/// Returns the identity Transform when no solved Frame is present: either the
/// scope had no solvable relate-solve, or the driving-set solve failed (Infeasible
/// / non-convergent) and the build pass ALREADY emitted an `Error` diagnostic that
/// fails the build. In that case the sub degrades to identity rather than this arm
/// emitting a second, duplicate error.
pub(super) fn eval_auto_sub_pose(
    scope: &str,
    sub: &str,
    values: &ValueMap,
    diagnostics: &mut Vec<Diagnostic>,
) -> reify_ir::Value {
    let cell = crate::relate_solve::auto_pose_cell(scope, sub);
    match values.get(&cell).cloned() {
        Some(reify_ir::Value::Frame { origin, basis }) => {
            frame_to_pose_transform(*origin, *basis, diagnostics)
        }
        // The solve may already produce a Transform directly; pass it through.
        Some(t @ reify_ir::Value::Transform { .. }) => t,
        // No solved Frame (no relations, or a failed solve that already errored).
        _ => identity_pose_transform(),
    }
}

/// Decompose a `Value::Transform` into raw quaternion + SI-metre translation
/// arrays for building a kernel-agnostic `reify_ir::GeometryOp::ApplyTransform`
/// (T5 step-8/10), with the translation triple LENGTH-gated through the
/// Contract C chokepoint (task 5747, units-length ζ / R8).
///
/// Accepts `Transform { rotation: Orientation { w, x, y, z }, translation:
/// Vector([s0, s1, s2]) }` where each translation component is a finite LENGTH
/// `Scalar`; returns `Ok(([w,x,y,z], [tx,ty,tz]))` with the translation read
/// straight off `Scalar.si_value` (SI metres).
///
/// TWO KINDS OF FAILURE, deliberately kept apart — the distinction is the whole
/// point of this function existing beside [`decompose_transform_to_arrays`]:
///
/// - a wrong SHAPE (non-`Transform`, non-`Orientation` rotation, a translation
///   that is not a 3-component `Vector`) calls `on_shape_mismatch` and returns
///   ITS `String` as the `Err`. The closure both PUSHES the caller's pre-ζ
///   `Diagnostic` and RETURNS its pre-ζ `Err` text, which is what keeps every
///   caller's shape wording byte-identical across ζ. It is forwarded WHOLE to
///   [`accept_length_point3`]'s own `shape_err`, so the two halves travel
///   together down every path and neither can be dropped;
/// - a wrong DIMENSION is a UNITS rejection, handed WHOLE to
///   [`accept_length_point3`] under the names `translation.x|y|z`. That helper
///   already owns the C1 wording, the `Severity::Error` +
///   `DiagnosticCode::DimensionedArgRejected` promotion (task 5743), D10's
///   `unresolved (Undef)` message and the FIRST-error-wins / all-failures-at-once
///   precedence across the triple, so none of it is re-derived here.
///
/// R8's user-visible change is the SECOND branch's MESSAGE, not an exit code:
/// pre-ζ a bare or wrong-dimension translation was already dropped, but under
/// the generic `'transform' arg is not a valid Transform<3>`, which names
/// neither the offending coordinate nor the fix. The one genuine accept→reject
/// flip is a `Scalar{DIMENSIONLESS}` component, which pre-ζ reached the kernel
/// as that many SI METRES.
///
/// `accept_length_point3` admits `Value::Point | Value::Vector`; a `Transform`
/// translation is always a `Vector`, so the explicit `Value::Vector` check stays
/// HERE rather than silently widening the shape this decoder accepts.
///
/// `reify_stdlib`'s own `decompose_transform` is private, so this local
/// pattern-match keeps the change inside reify-eval while feeding the IR op's
/// raw float arrays (the IR is kernel-agnostic by design).
pub(super) fn accept_transform_to_arrays(
    v: &reify_ir::Value,
    kind_label: impl std::fmt::Display + Copy,
    on_shape_mismatch: &dyn Fn(&mut Vec<Diagnostic>) -> String,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<([f64; 4], [f64; 3]), String> {
    let reify_ir::Value::Transform {
        rotation,
        translation,
    } = v
    else {
        return Err(on_shape_mismatch(diagnostics));
    };
    let reify_ir::Value::Orientation { w, x, y, z } = rotation.as_ref() else {
        return Err(on_shape_mismatch(diagnostics));
    };
    if !matches!(translation.as_ref(), reify_ir::Value::Vector(c) if c.len() == 3) {
        return Err(on_shape_mismatch(diagnostics));
    }
    // The translation SHAPE is already known good, so `accept_length_point3`'s
    // own `shape_err` arm is unreachable from here (the guard above admits a
    // strict SUBSET of what the helper does). It is wired to the SAME closure
    // anyway, forwarded WHOLE, so a future widening of either shape check keeps
    // both halves of the rejection — the pushed `Diagnostic` and the `Err` text.
    let t = accept_length_point3(
        translation.as_ref(),
        ["translation.x", "translation.y", "translation.z"],
        kind_label,
        on_shape_mismatch,
        diagnostics,
    )?;
    Ok(([*w, *x, *y, *z], t))
}

/// QUIET `Option` wrapper over [`accept_transform_to_arrays`] — the same gate,
/// with every diagnostic swallowed and every failure collapsed back to `None`.
///
/// It survives ζ because its two remaining callers are POSE READERS that must
/// stay silent: `interferes` / `min_clearance`'s per-body `world_transform`
/// (~:5746) and `walk_templates`' `composed_world` (~:11704). Both already treat
/// `None` as "identity / not decomposable → use the raw handle, no kernel op",
/// and both read transforms that are LENGTH BY CONSTRUCTION —
/// `identity_pose_transform` and `compose_pose_chain`'s seed both mint
/// `reify_ir::Value::length(0.0)`, `frame_to_pose_transform` already hard-requires
/// LENGTH components, and `reify_stdlib::compose_transforms` requires
/// `t1_dim == t2_dim` so composition preserves the dimension. A rejection there
/// is therefore unreachable in production, and emitting one would DOUBLE-REPORT
/// a failure the pose producer has already diagnosed.
///
/// Routing them through the gate rather than leaving a second un-gated decoder
/// is what makes this ONE gate instead of two — the silence is a caller policy,
/// not a hole.
pub(super) fn decompose_transform_to_arrays(v: &reify_ir::Value) -> Option<([f64; 4], [f64; 3])> {
    let mut sink = Vec::new();
    accept_transform_to_arrays(v, "transform", &|_| String::new(), &mut sink).ok()
}

/// Decode a `Value::Orientation` quaternion into an `(axis, angle_rad)` pair
/// suitable for `GeometryOp::Rotate`.
///
/// Replicates the `orient_to_axis_angle` math from `reify-stdlib`
/// (its `orientation` module) as a local helper feeding raw float arrays into the
/// IR op.  The stdlib function is `pub(crate)` and returns a `Value::Map` —
/// awkward to consume here; same rationale as `decompose_transform_to_arrays`.
///
/// Identity/near-identity quaternions (|v| < 1e-12) decode to the canonical
/// no-op `([1.0, 0.0, 0.0], 0.0)` — never `([0.0, 0.0, 0.0], 0.0)`, because
/// the kernel Rotate handler rejects zero-length axes.
pub(super) fn decode_orientation_to_axis_angle(
    v: &reify_ir::Value,
) -> Option<([f64; 3], f64)> {
    let reify_ir::Value::Orientation { w, x, y, z } = v else {
        return None;
    };
    if !reify_ir::quaternion_is_finite(*w, *x, *y, *z) {
        return None;
    }
    let v_norm = (x * x + y * y + z * z).sqrt();
    if v_norm < 1e-12 {
        return Some(([1.0, 0.0, 0.0], 0.0));
    }
    let angle = 2.0 * v_norm.atan2(*w);
    let axis = [x / v_norm, y / v_norm, z / v_norm];
    Some((axis, angle))
}

/// Left-fold a chain of pose `Value::Transform`s into a single world transform
/// via the quaternion-correct `transform_compose` builtin (T5 step-8/10).
///
/// Seeds with the identity Transform and folds `transform_compose(acc, next)`
/// left-to-right, so the result is `pose_0 ∘ pose_1 ∘ … ∘ pose_n` (mirrors the
/// proven left-fold in `reify_stdlib::loop_closure::chain_transform`). An empty
/// chain returns the identity Transform unchanged. Reuses the already-tested
/// stdlib builtin rather than hand-rolling quaternion math; `reify-eval` already
/// depends on `reify-stdlib`.
pub(crate) fn compose_pose_chain(poses: &[reify_ir::Value]) -> reify_ir::Value {
    fold_pose_chain(poses.iter())
}

/// Compose exactly two poses — `parent ∘ child` — without cloning either operand.
///
/// Identical in result to `compose_pose_chain(&[parent.clone(), child.clone()])`
/// BY CONSTRUCTION: both delegate to the same [`fold_pose_chain`] seeded with the
/// same identity, and that equivalence is pinned by
/// `compose_pose_pair_equals_two_element_chain`.
///
/// Exists because `compose_pose_chain` takes `&[reify_ir::Value]`, so building a
/// two-element array literal for it MOVES its elements — forcing the caller to
/// clone both operands on top of the clone `eval_builtin`'s owned-`&[Value]`
/// signature already requires internally. The placement walk composes exactly two
/// poses per sub and needs `sub_pose` to stay alive for
/// [`diagnose_pose_composition_failure`], so it pays that cost on every sub of
/// every walk; borrowing halves it.
pub(super) fn compose_pose_pair(
    parent: &reify_ir::Value,
    child: &reify_ir::Value,
) -> reify_ir::Value {
    fold_pose_chain([parent, child].into_iter())
}

/// The shared left-fold behind [`compose_pose_chain`] and [`compose_pose_pair`].
///
/// Kept as ONE body so the two entry points cannot drift: a change to the seed or
/// to the builtin dispatched here lands in both. The `next.clone()` is forced by
/// `reify_stdlib::eval_builtin`'s `&[Value]` (owned) argument slice and is the
/// only clone either entry point performs.
fn fold_pose_chain<'a>(poses: impl Iterator<Item = &'a reify_ir::Value>) -> reify_ir::Value {
    poses.fold(identity_pose_transform(), |acc, next| {
        reify_stdlib::eval_builtin("transform_compose", &[acc, next.clone()])
    })
}

/// The translation dimension of a pose [`reify_ir::Value::Transform`], if it has one.
///
/// Goes through the `translation` field on purpose: `Value::dimension()` called
/// on a `Transform` itself falls into that method's catch-all arm and reports
/// `DIMENSIONLESS` for EVERY transform, which would make a genuine LENGTH pose
/// indistinguishable from the dimensionless one this diagnostic exists to catch.
/// `Value::Vector(items).dimension()` correctly derives from item 0.
///
/// Returns `None` for a non-`Transform`, and for a translation whose three
/// components do not agree on a single dimension — the latter is a MALFORMED
/// pose that `decompose_xyz3` rejects before `compose_transforms`' dimension
/// gate is ever reached, so claiming a clean two-dimension mismatch for it
/// would be a fabricated diagnosis.
fn pose_translation_dimension(v: &reify_ir::Value) -> Option<reify_core::DimensionVector> {
    let reify_ir::Value::Transform { translation, .. } = v else {
        return None;
    };
    let reify_ir::Value::Vector(items) = translation.as_ref() else {
        return None;
    };
    if items.len() != 3 {
        return None;
    }
    let dim = items[0].dimension();
    if items[1].dimension() != dim || items[2].dimension() != dim {
        return None;
    }
    Some(dim)
}

/// Classify a failed sub-pose composition into a build-failing [`Diagnostic`],
/// or `None` when nothing went wrong here.
///
/// # Why this exists
///
/// `compose_pose_chain` folds through `reify_stdlib::eval_builtin`'s
/// `transform_compose`, whose `compose_transforms` implementation returns a bare
/// `Value::Undef` when the two operands' translation dimensions differ — and
/// `eval_builtin` has no diagnostic channel to report that. The `Undef` then
/// falls into `decompose_transform_to_arrays`' `None` arm at the placement site,
/// which is indistinguishable from a genuine identity pose, so no
/// `ApplyTransform` op is issued and the whole child subtree is SILENTLY placed
/// at the world origin. A `.ri` source with `at transform3(orient_identity(),
/// vec3(5.0, 0.0, 0.0))` — a legal but dimensionless pose, since `transform3`
/// performs no dimension validation — therefore passed `reify check` clean and
/// exported a wrong STEP file with zero diagnostics (task 6099).
///
/// This is a pure function so it can be unit-tested directly: its call site,
/// `walk_placed_realizations`, takes 16 arguments including a
/// `&mut BTreeMap<String, Box<dyn GeometryKernel>>`.
///
/// # Contract
///
/// - `None` when `child_world` is not `Undef` (the composition succeeded).
/// - `None` when either origination guard fires (see their inline rationale).
/// - Otherwise ALWAYS `Some(Diagnostic::error(..))` naming `sub_name` and
///   `scope` — with both dimension labels and a remedy hint when the failure
///   really was a two-dimension mismatch, and a generically-worded message
///   otherwise.
///
/// The result is deliberately keyed on `(sub_name, scope)` only, so it is stable
/// across containment paths; the call site routes it through
/// [`push_pose_diagnostic_deduped`] so a template reached through N paths still
/// reports one authoring mistake once. The returned diagnostic carries no
/// [`reify_core::DiagnosticCode`] and no span label: minting a code for it means
/// adding a variant to `reify-core`, and anchoring a label means threading the
/// `at` clause's span into `walk_placed_realizations`, both of which are outside
/// task 6099's locked scope and are filed as follow-up work. Until then,
/// downstream consumers must match on the message text, and reify-cli's
/// code-keyed dedup helpers cannot see these diagnostics — which is exactly why
/// the dedup has to happen here.
///
/// **Invariant.** There is NO path from an `Undef` `child_world` back to `None`
/// once both guards have been cleared. That is what makes "a failed pose is
/// never silently swallowed into an identity fallback" structurally true rather
/// than incidental: `compose_transforms` has several rejection paths BESIDE its
/// dimension gate — a mixed-dimension or non-finite translation is refused by
/// `decompose_xyz3` before that gate is reached, and a degenerate quaternion by
/// `normalize_quat_input` after it has already passed — and a classifier that
/// only recognised the dimension mismatch would re-open the exact silent drop
/// this function exists to close. Pinned by
/// `pose_composition_non_uniform_translation_dimensions_is_diagnosed` and
/// `pose_composition_degenerate_rotation_is_diagnosed`.
pub(super) fn diagnose_pose_composition_failure(
    parent_world: &reify_ir::Value,
    sub_pose: &reify_ir::Value,
    child_world: &reify_ir::Value,
    scope: &str,
    sub_name: &str,
) -> Option<Diagnostic> {
    if !matches!(child_world, reify_ir::Value::Undef) {
        return None;
    }

    // Origination guard 1 — the failure happened at a SHALLOWER level.
    //
    // `child_world` is written back as the next level's `composed_world`, and
    // `transform_compose` returns `Undef` whenever EITHER operand is not a
    // well-formed Transform. So one bad pose at depth 1 poisons every deeper
    // composition; without this guard a depth-N subtree emits N copies of the
    // same error for a single authoring mistake, and the message's "the sub you
    // must edit is `X`" promise becomes false at every level but the first.
    // Do not "simplify" this away — pinned by
    // `pose_composition_silent_when_parent_world_already_undef`.
    if matches!(parent_world, reify_ir::Value::Undef) {
        return None;
    }

    // Origination guard 2 — this sub's pose ALREADY reported itself.
    //
    // `eval_sub_pose`'s catch-all arm pushes its own `Diagnostic::error`
    // ("`at` pose expression must evaluate to a Transform or Frame") for a pose
    // that failed to evaluate, then returns `Undef` — which composes to an
    // `Undef` child here. Firing again would double-report one mistake.
    // Pinned by `pose_composition_silent_when_sub_pose_already_undef`.
    if matches!(sub_pose, reify_ir::Value::Undef) {
        return None;
    }

    let parent_dim = pose_translation_dimension(parent_world);
    let sub_dim = pose_translation_dimension(sub_pose);

    if let (Some(pd), Some(sd)) = (parent_dim, sub_dim)
        && pd != sd
    {
        return Some(Diagnostic::error(format!(
            "sub `{sub_name}` in structure `{scope}`: its `at` pose has a \
             {} translation, but the enclosing world pose is {} — the two \
             cannot be composed, so `{sub_name}` would be placed at the origin. \
             Give the pose length-dimensioned components, e.g. \
             `vec3(5.0mm, 0.0mm, 0.0mm)`.",
            sd.diagnostic_dimension_label(),
            pd.diagnostic_dimension_label(),
        )));
    }

    // Generic arm — the composition failed for a reason that is NOT a clean
    // two-dimension mismatch, so say so without fabricating one. Reached when a
    // translation vector's components disagree or are non-finite, or when a
    // rotation quaternion is degenerate; see the invariant above for why this
    // must never become a `None`.
    Some(Diagnostic::error(format!(
        "sub `{sub_name}` in structure `{scope}`: its `at` pose could not be \
         composed with the enclosing world pose, so `{sub_name}` would be \
         placed at the origin. Check that the pose's translation components \
         are finite and share one dimension (e.g. \
         `vec3(5.0mm, 0.0mm, 0.0mm)`) and that its rotation is a non-degenerate \
         quaternion."
    )))
}

/// Push a [`diagnose_pose_composition_failure`] diagnostic onto `diagnostics`,
/// unless an identical one is already there.
///
/// # Why this is needed on top of the origination guards
///
/// Those guards are DEPTH-wise: they stop one bad pose from re-reporting at every
/// level of the subtree it poisons. This is the BREADTH-wise counterpart. The
/// classifier's message is keyed on `(sub_name, scope)` — the two names the author
/// needs in order to find the offending `at` clause — and the call site sits inside
/// `walk_placed_realizations`' `for sub in &template.sub_components` loop. A
/// template instantiated under N parents (or reached through N containment paths,
/// as in `sub_placement_surfacing.rs`'s
/// `shared_child_surfaces_under_each_parent_from_one_handle`) is therefore walked N
/// times, and one authoring mistake yields N byte-identical errors.
///
/// Nothing downstream can collapse them: `cmd_build` prints `result.diagnostics`
/// straight through `report_eval_output`, and reify-cli's `merge_build_diagnostics`
/// dedup helpers key on `DiagnosticCode`, which `Diagnostic::error` leaves `None`.
/// So the walk must not emit the duplicates in the first place.
///
/// Compares `(severity, message)` rather than identity: `Diagnostic` derives no
/// `PartialEq`, and those two fields are exactly what a reader would see twice.
/// The scan is `O(len)` but runs ONLY on the failure path, which is by definition
/// a build that is about to fail. Pinned by
/// `pose_diagnostic_push_is_deduplicated` and the e2e
/// `shared_template_with_bad_pose_errors_once_per_authoring_mistake`.
pub(super) fn push_pose_diagnostic_deduped(diagnostics: &mut Vec<Diagnostic>, d: Diagnostic) {
    if diagnostics
        .iter()
        .any(|prev| prev.severity == d.severity && prev.message == d.message)
    {
        return;
    }
    diagnostics.push(d);
}

#[cfg(test)]
mod tests;
