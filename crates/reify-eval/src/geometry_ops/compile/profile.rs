//! The profile family: `rectangle`, `circle`, `polygon` and `ellipse`, each
//! compiled by a `profile_*` fn that [`compile_profile`]'s exhaustive match over
//! `ProfileKind` dispatches to.

use reify_core::Diagnostic;
use reify_solver_elastic::DEGENERATE_RING_AREA_TOLERANCE;

use crate::op_env::OpEnv;
use crate::geometry_ops::args::named::{
    CoordName, accept_variadic_length_args, eval_all_args_to_values, required_length_args,
};

/// Read a GROUP of PROFILE DIMENSION slots — a rectangle's `width`/`height`, a
/// circle's `radius`, an ellipse's `semi_major`/`semi_minor` — and require each
/// to be POSITIVE.
///
/// This is `required_length_values` with one extra judgement layered on top,
/// and the division of labour between the two is the whole design:
///
/// * [`required_length_args`], which this delegates to, already settles that
///   every slot is a FINITE LENGTH — Contract C1's three-state mapping (task
///   5743 routed the profile slots through it). A bare `Real`/`Int` or a
///   wrong-dimension `Scalar` is an `Error` carrying
///   [`reify_core::DiagnosticCode::DimensionedArgRejected`]; a NaN/±inf LENGTH
///   `Scalar` is a `Warning`; an `Undef` slot drops the op with the distinct
///   `unresolved (Undef)` wording. NONE of those states can reach the sign loop
///   below, so this helper deliberately has no non-finite arm and no `Undef`
///   arm — either one would be dead code implying the LENGTH gate had not run.
/// * What that gate leaves open, and what this closes, is the SIGN.
///   `circle(0mm)` and `rectangle(-30mm, 50mm)` are finite LENGTHs, so Contract
///   C accepts them, and nothing downstream rejects them either: the mesher's
///   `validate_boundary` only rejects a ring whose |signed area| falls below
///   [`DEGENERATE_RING_AREA_TOLERANCE`], and `w*h == -0.0015` clears that
///   comfortably. A negative dimension therefore produced a geometrically
///   meaningless (clockwise, inside-out) cross-section with no diagnostic
///   anywhere, and a zero one a degenerate face.
///
/// The OCCT kernel does already reject these inputs BY NAME inside
/// `kernel.execute()` — `"rectangle_profile width must be a finite positive
/// value"` and its siblings in `reify-kernel-occt/src/lib.rs` — so the gain
/// here is NOT better wording. It is WHEN the rejection fires and WHAT it
/// arrives as: there, a `GeometryError::OperationFailed` raised only once the
/// op has been compiled and dispatched, and only on the OCCT path; here, a
/// build-time `Diagnostic` ahead of dispatch, on every path.
///
/// # `PROFILE` is in the name because it is in the MESSAGE
///
/// Unlike its family-agnostic [`required_length_args`] /
/// `required_length_values` siblings, this helper hardcodes the noun
/// `profile` in its diagnostic ("… profile dropped: …", "profile dimensions
/// must be > 0"). The same defect class exists for PRIMITIVE dimensions
/// (`box`/`cylinder`/`sphere` — all likewise LENGTH-gated but sign-open), and
/// reusing this verbatim there would emit "box profile dropped: …", a wrong
/// noun in user-facing output. The name says `profile` so that mismatch is
/// caught at the call site rather than in a user's console. Extending to the
/// primitive family means lifting the noun to a parameter, not calling this
/// as-is.
///
/// # The FIRST bad dimension short-circuits
///
/// [`required_length_args`] deliberately reads its whole group before
/// returning, so a wholly bare gesture is diagnosed in one build. The SIGN loop
/// deliberately does not: it returns on the first failure, giving exactly one
/// `Warning` here plus one `Error` at the caller, per the anti-cascade contract
/// on `eval_named_arg`. The reasoning that makes all-at-once right for the
/// LENGTH gate does not carry over — a group is bare in every member because
/// dimensionlessness is a property of how the author wrote the whole gesture,
/// whereas a sign error is per-slot.
///
/// # An accepted dimension is stored exactly as an ungated one would be
///
/// The `Ok` arm hands back `si.map(reify_ir::Value::length)` — byte-identical
/// to what `required_length_values` stores — so gating a profile for SIGN
/// changes nothing about the IR representation of an accepted dimension, and
/// the golden characterization snapshots are untouched.
fn required_positive_profile_dimensions<const N: usize>(
    names: [&str; N],
    kind_label: impl std::fmt::Display + Copy,
    args: &[(String, reify_ir::CompiledExpr)],
    env: &OpEnv<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<[reify_ir::Value; N], String> {
    let si = required_length_args(
        names,
        kind_label,
        args,
        env,
        diagnostics,
    )?;
    for (value, name) in si.iter().zip(names) {
        if *value <= 0.0 {
            diagnostics.push(Diagnostic::warning(format!(
                "{} profile dropped: {}={} is not positive (profile dimensions must be > 0)",
                kind_label, name, value
            )));
            return Err(format!("non-positive {} dimension '{}'", kind_label, name));
        }
    }
    Ok(si.map(reify_ir::Value::length))
}

fn profile_rectangle(
    kind: &reify_compiler::ProfileKind,
    args: &[(String, reify_ir::CompiledExpr)],
    env: &OpEnv<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<reify_ir::GeometryOp, String> {
    let [width, height] = required_positive_profile_dimensions(
        ["width", "height"],
        kind,
        args,
        env,
        diagnostics,
    )?;
    Ok(reify_ir::GeometryOp::RectangleProfile { width, height })
}

fn profile_circle(
    kind: &reify_compiler::ProfileKind,
    args: &[(String, reify_ir::CompiledExpr)],
    env: &OpEnv<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<reify_ir::GeometryOp, String> {
    // One gated slot, so the group form is called at `N == 1` — nothing to
    // short-circuit past, exactly as in `prim_sphere`. It is the GROUP form
    // rather than `required_length_value` because the positive-dimension
    // judgement lives there.
    let [radius] = required_positive_profile_dimensions(
        ["radius"],
        kind,
        args,
        env,
        diagnostics,
    )?;
    Ok(reify_ir::GeometryOp::CircleProfile { radius })
}

fn profile_polygon(
    kind: &reify_compiler::ProfileKind,
    args: &[(String, reify_ir::CompiledExpr)],
    env: &OpEnv<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<reify_ir::GeometryOp, String> {
    // Per-arg triage (task 5661's R2 residual) lives in ONE place — the shared
    // table in `accept_variadic_length_args`' doc, which task 5752's
    // closure-guard allowlist lifts verbatim — and is deliberately NOT restated
    // here; polygon's row is `every arg (2n, n>=3)` → LENGTH.
    //
    // Three DELIBERATE wording/behaviour deltas, all inherited from the shared
    // chokepoint rather than chosen here (which is the point — Contract C
    // wording is byte-identical BY CONSTRUCTION, not by convention):
    //
    //   ERR TEXT — the local "polygon() has invalid (non-numeric or non-finite)
    //   coordinates" becomes the shared "missing or non-Length argument
    //   '{coord}' for polygon", or "argument '{coord}' for polygon is
    //   unresolved (Undef)" for an Undef position (PRD D10 / INV-SF-1).
    //
    //   NO UN-GATED BRANCH — `accept_variadic_length_args`' "failed to evaluate
    //   all polygon args to f64" wording is unreachable here, because every
    //   position is gated. Same shape as `interp` and `bezier`.
    //
    //   MULTIPLICITY — a non-finite vertex is now reported for EVERY bad
    //   position in one build, not just the first: the pre-5661 reader
    //   short-circuited via `collect::<Option<_>>()`.
    //
    // The Contract C label stays the literal `"polygon"`, which here happens to
    // equal `ProfileKind::Polygon`'s `Display` — unlike `CurveKind::InterpCurve`,
    // which renders `interp_curve`. Spelling it out keeps today's label bytes.
    // (The parameter is now bound as `kind` rather than `_kind`, because task
    // 5664's degenerate-ring diagnostic below renders it; the literal above is
    // deliberately NOT switched over with it, so the Contract C wording stays
    // byte-stable independently of `Display`.)
    let vals = eval_all_args_to_values(args, env);
    let coords = accept_variadic_length_args(
        "polygon",
        args,
        &vals,
        &|i| Some(CoordName::xy(i)),
        diagnostics,
    )?;
    let points: Vec<[f64; 2]> = coords.chunks_exact(2).map(|c| [c[0], c[1]]).collect();
    // A well-formed-arity but ZERO-AREA ring (e.g. three collinear points)
    // clears the compiler-side arity guard and used to survive all the way to
    // a late, opaque `Mesh2dError::DegenerateBoundary`. Catch it here instead.
    // The check is on `abs()`, so a clockwise (negative-area) ring is fine —
    // winding order is not this gate's business. A ring that encloses area but
    // does so more than once is a separate defect, caught by the sweep that
    // follows.
    //
    // Both the shoelace formula and the threshold are SHARED:
    // `reify_solver_elastic`'s crate-root `ring_signed_area_2d` and
    // `DEGENERATE_RING_AREA_TOLERANCE`, exactly what `validate_boundary` applies
    // to each ring before meshing. So this gate is a strict PRE-IMAGE of that
    // one by construction: a ring rejected here would certainly have been
    // rejected there, while one accepted here can still fail downstream for
    // other reasons. (`sweep_classifier.rs` already uses that crate, so this
    // adds no new dependency edge.)
    //
    // No separate `points.len() < 3` arity guard: `ring_signed_area_2d` returns
    // exactly 0.0 for any ring of fewer than 3 points, and `0.0 <` the
    // tolerance, so an under-3-point ring is caught by this same area test.
    // Adding the arity disjunct would be dead as a distinct branch and would
    // imply the two conditions were independent.
    let signed_area = reify_solver_elastic::ring_signed_area_2d(&points);
    if signed_area.abs() < DEGENERATE_RING_AREA_TOLERANCE {
        diagnostics.push(Diagnostic::warning(format!(
            "{} profile dropped: {} point(s) enclose a degenerate signed area of {} \
             (the ring must enclose a non-zero area)",
            kind,
            points.len(),
            signed_area
        )));
        return Err(format!("degenerate (zero-area) {} profile", kind));
    }
    // A ring can clear the area gate and still describe no well-defined
    // region, by crossing itself. Same shared-predicate routing as the area
    // check above, and same rejection shape. Runs SECOND deliberately: this
    // sweep is O(n²) where the area test is O(n), and a ring that is both
    // zero-area and self-crossing should be diagnosed by the more fundamental
    // defect — pinned by `..._zero_area_bowtie_reports_degeneracy`.
    //
    // What counts as a crossing, and why the predicate carries no tolerance,
    // is stated once on `ring_self_intersects_2d` itself; it is not restated
    // here, so there is no second copy to drift.
    if let Some((i, j)) = reify_solver_elastic::ring_self_intersects_2d(&points) {
        diagnostics.push(Diagnostic::warning(format!(
            "{} profile dropped: edge {} crosses edge {} \
             (the ring must not self-intersect)",
            kind, i, j
        )));
        return Err(format!("self-intersecting {} profile", kind));
    }
    Ok(reify_ir::GeometryOp::PolygonProfile { points })
}

fn profile_ellipse(
    kind: &reify_compiler::ProfileKind,
    args: &[(String, reify_ir::CompiledExpr)],
    env: &OpEnv<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<reify_ir::GeometryOp, String> {
    // Named in semi_major-then-semi_minor order: the LENGTH gate reports every
    // bad member, then the sign check short-circuits on the first, so two
    // negative semi-axes yield exactly one Warning naming `semi_major`.
    let [semi_major, semi_minor] = required_positive_profile_dimensions(
        ["semi_major", "semi_minor"],
        kind,
        args,
        env,
        diagnostics,
    )?;
    Ok(reify_ir::GeometryOp::EllipseProfile {
        semi_major,
        semi_minor,
    })
}

/// Compile a profile op: one exhaustive match over `ProfileKind` (no `_` arm), so a new
/// variant is a compile error here until it is routed to its compile fn.
/// A catch-all arm fails clippy: `wildcard_enum_match_arm` catches one standing in for two
/// or more variants, and `match_wildcard_for_single_variants` catches one standing in for one.
#[deny(
    clippy::wildcard_enum_match_arm,
    clippy::match_wildcard_for_single_variants
)]
pub(super) fn compile_profile(
    kind: &reify_compiler::ProfileKind,
    args: &[(String, reify_ir::CompiledExpr)],
    env: &OpEnv<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<reify_ir::GeometryOp, String> {
    use reify_compiler::ProfileKind;
    match kind {
        ProfileKind::Rectangle => profile_rectangle(kind, args, env, diagnostics),
        ProfileKind::Circle => profile_circle(kind, args, env, diagnostics),
        ProfileKind::Polygon => profile_polygon(kind, args, env, diagnostics),
        ProfileKind::Ellipse => profile_ellipse(kind, args, env, diagnostics),
    }
}
