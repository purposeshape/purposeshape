//! Named-argument decoding for geometry-op compilation
//! (selector-resolution-factoring β, task 8748).
//!
//! Reads a compiled op's named arguments through an `OpEnv` and gates each
//! one by kind: LENGTH, ANGLE and dimensionless scalars, variadic length
//! lists, length points, and the `Plane` / `Axis` / `Direction` datums.
//! Every rejection is a labelled diagnostic, never a silent default.
//!
//! # Naming the LENGTH readers
//!
//! A LENGTH reader that returns [`Length`] carries no unit suffix:
//! [`required_length_arg`], [`required_lengths`], [`required_length_point3`]
//! and [`accept_point3_lengths`]. The `required_*` readers look an argument up
//! by name; the `accept_*` readers classify a `Value` already in hand.
//! `required_length_value(s)` re-wrap the typed read as a LENGTH `Value` for
//! the `GeometryOp` fields that are still `Value`.
//!
//! A NEW adapter that returns SI-metre `f64`s ends in `_si`. Four older ones
//! keep their names: [`required_length_args`], which is the plural of
//! [`required_length_arg`] yet returns `[f64; N]`; [`required_length_point3_arg`];
//! [`accept_length_point3`]; and [`optional_length_value`], which returns an
//! `Option<f64>` (its `_value` names the `Value` it takes). Their callers are
//! in compile/{mod,pattern,profile,sweep,transform}.rs and pose.rs, outside
//! kernel-interface θ₁'s file scope. A leaf that retypes one of those callers
//! renames the adapter to the `_si` form, or removes it once no caller is left.

use reify_core::Diagnostic;
use reify_ir::{Angle, Length, QuantityAcceptance, UnitVec3, decode_direction};

use crate::op_env::OpEnv;

/// Minimum meaningful distance in meters (1 picometer).
///
/// Distances with `|v| < DEGENERATE_LENGTH_M` cannot produce a well-defined
/// solid — any kernel attempting to extrude / sweep at sub-picometer lengths
/// is likely to return an opaque error. Named constants (not bare literals)
/// also let future refactors relocate the tolerance without a regex sweep.
/// Boundary semantics are pinned by
/// `build_extrude_distance_{just_below,at}_threshold_*` tests.
pub(in crate::geometry_ops) const DEGENERATE_LENGTH_M: f64 = 1e-12;

/// Minimum meaningful angle in radians (sub-picoradian).
///
/// Revolve angles with `|a| < DEGENERATE_ANGLE_RAD` cannot produce a
/// well-defined revolved solid. Boundary semantics are pinned by
/// `build_revolve_angle_*_threshold_*` tests.
pub(in crate::geometry_ops) const DEGENERATE_ANGLE_RAD: f64 = 1e-12;

/// Look up a named argument in `args`, evaluate it, and return the resulting
/// `Value`.  If the argument is absent, push a `Warning` diagnostic and return
/// `None`.  Callers that need a finite `f64` should use a dimension-checked
/// reader ([`required_length_arg`], [`required_angle_arg`] or
/// [`required_dimensionless_arg`]), which also diagnoses a wrong dimension or a
/// non-finite value.
///
/// Fail-fast / anti-cascade contract: the caller is expected to propagate the
/// `None` via `.ok_or_else(...)?` so `compile_geometry_op` short-circuits with
/// a single Error before any downstream type-coercion check can fire. This
/// produces exactly one Warning + one Error per missing arg — no
/// "expected Geometry, found Undef" cascade. That invariant is regression-locked
/// by `build_primitive_missing_arg_emits_exactly_one_compile_warning` in
/// `tests/geometry_error_handling.rs`.
pub(in crate::geometry_ops) fn eval_named_arg(
    name: &str,
    kind_label: impl std::fmt::Display,
    args: &[(String, reify_ir::CompiledExpr)],
    env: &OpEnv<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<reify_ir::Value> {
    let value = lookup_named_arg_value(name, args, env);
    if value.is_none() {
        diagnostics.push(Diagnostic::warning(format!(
            "missing required geometry argument '{}' for {}",
            name, kind_label
        )));
    }
    value
}

/// The SINGLE owner of the name-to-expression binding rule for a geometry
/// builtin's named argument: find it in `args`, evaluate it, and return the
/// `Value`. Absent is `None`, and this helper has no opinion about that — it
/// pushes no diagnostic, so each arity layers its OWN absent-arg policy on top.
///
/// That split is the whole reason it exists: [`eval_named_arg`] adds the
/// missing-arg Warning (REQUIRED), [`optional_length_value`]'s callers pass the
/// `None` straight through to a documented default (OPTIONAL), and
/// `isosurface`'s `adaptive` defaults to `false`. Only the POLICY differs, so
/// only the policy is written three times. It matters that the lookup itself is
/// written once, because live task #6313 is a proposal to CHANGE this rule —
/// geometry builtins bind by position today, not by label.
pub(in crate::geometry_ops) fn lookup_named_arg_value(
    name: &str,
    args: &[(String, reify_ir::CompiledExpr)],
    env: &OpEnv<'_>,
) -> Option<reify_ir::Value> {
    let (_, expr) = args.iter().find(|(n, _)| n == name)?;
    Some(env.eval(expr))
}

/// Outcome of [`eval_named_arg_length`]. Three-state rather than `Option<f64>`
/// so callers can report an UNRESOLVED argument accurately instead of claiming
/// it was missing or wrongly-dimensioned (reviewer note, task 5214 amendment).
#[derive(Debug, PartialEq)]
enum LengthArg {
    /// A finite LENGTH-dimensioned `Value::Scalar`, as the [`reify_ir::Length`]
    /// that `Length::accept` minted from it.
    Length(reify_ir::Length),
    /// The argument evaluated to `Value::Undef` — not YET resolved (an
    /// unresolved param, or a `ValueMap` cell still empty during a partial /
    /// fixpoint build), as opposed to *wrong*. No diagnostic was pushed
    /// (quiet degradation, matching `positional::resolve_spec_arg`'s `Undefined` arm).
    Unresolved,
    /// The argument is missing, non-finite, or defined-but-not-a-LENGTH (a bare
    /// `Real`/`Int` or a wrong-dimension `Scalar`). Exactly one diagnostic
    /// describing which has already been pushed: `Severity::Error` carrying
    /// `DiagnosticCode::DimensionedArgRejected` for the DIMENSION rejection
    /// (task 5743), `Severity::Warning` for the missing-arg and non-finite arms.
    /// See [`eval_named_arg_length`]'s table for the per-state breakdown.
    Invalid,
}

/// Look up a named LENGTH-semantic argument, evaluate it with full context,
/// and require a finite LENGTH-dimensioned `Value::Scalar`.
///
/// This is the units chokepoint for the length-semantic args that reach an
/// `f64` through a NAMED-ARG read: the pattern spacings and origins, the
/// transform components and pivot, and the curve coordinates and radii. It is
/// NOT the chokepoint for every length-semantic
/// arg of a scalar-form geometry builtin — the modify + sweep MAGNITUDES
/// (`fillet` radius, `extrude` distance, …) are placed into their `GeometryOp`
/// field as a raw `Value` and coerced as SI metres only at the kernel boundary,
/// so they never pass through here at all. The authoritative position table —
/// and what stays un-gated, with the task that owns it — lives in the
/// `arg_acceptance` module doc, and is deliberately NOT restated here: one
/// list, one place to update when the next family is gated. Unlike a bare
/// `Value::as_f64` read, which silently reads a BARE
/// `Value::Real(10.0)` as **10 SI metres** and a `10mm` Scalar as `0.01` m —
/// this helper REJECTS a bare `Real`/`Int` or a wrong-dimension `Scalar`
/// (one `Severity::Error` carrying
/// [`reify_core::DiagnosticCode::DimensionedArgRejected`], worded by
/// `ArgRejection::message` — see the table below), so a dimensionless
/// spacing can never scatter instances 1000× too far, and a bare `translate`
/// component can never displace a part by a kilometre. Same hazard and
/// discipline as `joints::read_length3` (the canonical "reject bare Real to
/// avoid silent 40 m vs 40 mm" precedent) and `resolve_length_scalar_arg`;
/// the dimension classification + diagnostic
/// wording are delegated to `arg_acceptance::{accept_arg, length_spec}`.
///
/// | evaluated arg value                        | return                 | diagnostic pushed?      |
/// |--------------------------------------------|------------------------|-------------------------|
/// | missing arg                                | [`LengthArg::Invalid`] | yes — from `eval_named_arg` |
/// | `Value::Undef` (unresolved param/cell)     | [`LengthArg::Unresolved`] | no — quiet degradation |
/// | finite LENGTH `Scalar`                     | [`LengthArg::Length`]  | no                      |
/// | non-finite LENGTH `Scalar` (NaN / ±inf)    | [`LengthArg::Invalid`] | yes — `Severity::Warning` |
/// | bare `Real`/`Int`, wrong-dimension `Scalar`| [`LengthArg::Invalid`] | yes — `Severity::Error` + [`reify_core::DiagnosticCode::DimensionedArgRejected`] |
///
/// The last two rows differ deliberately, and the table is written to describe
/// the code rather than an aspiration. Only the DIMENSION rejection is promoted
/// to `Error` + code by task 5743 (contract C1(iv)): it is the one backed by an
/// `arg_acceptance::ArgRejection`, whose `message` solely owns the wording the
/// code documents. A non-finite LENGTH `Scalar` was `Accepted` by `accept_arg`
/// — it IS a Length, it is merely NaN/±inf — so it produces no `ArgRejection`
/// and cannot carry a dimension-rejection code; its promotion is tracked with
/// the other severity residuals in task 5743's follow-up rather than smuggled in
/// here.
///
/// Callers go through [`required_length_arg`] / [`required_length_value`],
/// which map each non-`Length` state to its own `Err` message so
/// `compile_geometry_op` short-circuits with a single Error and drops the op
/// (fail-closed), matching the `validate_pattern_count` rejection shape.
fn eval_named_arg_length(
    name: &str,
    kind_label: impl std::fmt::Display + Copy,
    args: &[(String, reify_ir::CompiledExpr)],
    env: &OpEnv<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) -> LengthArg {
    // A missing arg is `Invalid`, not `Unresolved`: `eval_named_arg` has
    // already pushed its own missing-arg Warning naming the culprit.
    let Some(value) = eval_named_arg(
        name,
        kind_label,
        args,
        env,
        diagnostics,
    ) else {
        return LengthArg::Invalid;
    };
    accept_length_value(name, kind_label, &value, diagnostics)
}

/// The VALUE-LEVEL core of the Contract C length gate: classify an
/// already-evaluated `Value` as a finite LENGTH, and push the rejection
/// diagnostic when it is not.
///
/// Lifted verbatim out of [`eval_named_arg_length`] (task 5658) so the two
/// routes into the chokepoint — the NAMED-ARG one and the VARIADIC one
/// ([`accept_variadic_length_args`]) — share ONE [`Length::accept`] call,
/// which classifies through `accept_arg(&value, &length_spec())` and is the
/// only mint of the [`Length`] it hands back. That is what makes their rejection wording
/// byte-identical BY CONSTRUCTION rather than by convention, which matters
/// because the wording is the user-facing contract (PRD decision D9): the
/// `expects Length` phrasing and the `5mm` migration hint are minted in exactly
/// one place, [`ArgRejection::message`](crate::arg_acceptance::ArgRejection),
/// and a second hand-rolled copy would drift the moment either is reworded.
///
/// The state table is [`eval_named_arg_length`]'s, minus the missing-arg row
/// (a variadic position cannot be missing — it is present or the arity check
/// already failed).
///
/// `name` is `impl Display + Copy` rather than `&str` so a caller whose name is
/// COMPUTED can hand over a lazy renderer instead of an eagerly-built `String`
/// ([`CoordName`], the arity-open variadic case). Every `to_string()` below sits
/// inside a rejection branch, so the accepted path renders nothing.
fn accept_length_value(
    name: impl std::fmt::Display + Copy,
    kind_label: impl std::fmt::Display + Copy,
    value: &reify_ir::Value,
    diagnostics: &mut Vec<Diagnostic>,
) -> LengthArg {
    match Length::accept(value) {
        QuantityAcceptance::Accepted(length) => LengthArg::Length(length),
        QuantityAcceptance::NonFinite(_) => {
            diagnostics.push(Diagnostic::warning(format!(
                "argument '{}' for {} evaluated to a non-finite Length",
                name, kind_label
            )));
            LengthArg::Invalid
        }
        QuantityAcceptance::Undefined => LengthArg::Unresolved,
        QuantityAcceptance::Rejected(rej) => {
            // SEVERITY: deliberately PROMOTED to Error (task 5743, units-length β).
            //
            // Contract C1(iv) requires the eval-layer rejection ITSELF to carry
            // Error severity, so `reify eval` exits nonzero through the PURE
            // severity gate at `reify-cli/src/main.rs` (INV-SF-2 — that gate is a
            // fold over Severity::Error with no per-code escalation list, so a new
            // code needs no registration there). The alternative considered and
            // REJECTED was leaving this a Warning and leaning on the paired
            // op-compile Error: it satisfies the exit code by accident rather than
            // by contract, and it labels a fail-closed rejection as advisory.
            //
            // The promotion is an exit-code NO-OP today: every caller routes the
            // resulting `Err` through `engine_build`'s "failed to compile geometry
            // operation" Error, which already drops the op. Only the severity LABEL
            // moves — so this is safe to land ahead of the slot migration.
            //
            // Because this is the SHARED value-level helper, the retrofit lands at
            // every already-shipped Contract C site at once, across BOTH routes into
            // it. NAMED-ARG route: pattern spacing (linear_pattern /
            // linear_pattern_2d), the mirror-plane origin, the circular-pattern axis
            // origin, the arbitrary-pattern offsets, and 5623's transform / sweep /
            // curve positions. VARIADIC route ([`accept_variadic_length_args`], task
            // 5658): the `interp` / `bezier` coordinate triples and the `nurbs` pole
            // span, joined by `polygon`'s 2-D vertex PAIRS when task 5661 landed.
            // Task 5743 then gated the raw-`Value` primitive/profile fields on top of
            // both. Picking the promotion up for the variadic route is a
            // BONUS of landing after 5658 rather than a cost: it is what makes
            // INV-SF-6 (a `DiagnosticCode` on every `ArgSpec`-backed rejection) hold
            // across the WHOLE merged Contract C surface, not just the half this
            // leaf gated.
            //
            // The wording is untouched — `ArgRejection::message` remains its sole
            // owner (see `DiagnosticCode::DimensionedArgRejected`'s doc), so the
            // ANGLE (PRD 3) and reader (PRD 5) follow-ups inherit identical text.
            diagnostics.push(rej.to_error(&kind_label.to_string(), &name.to_string()));
            LengthArg::Invalid
        }
    }
}

/// The SINGLE owner of the UNRESOLVED-argument wording, shared by every gated
/// dimension.
///
/// An `Undef` argument gets its own sentence rather than the dimension
/// rejection's: asserting "missing or non-Length" for a cell that is merely not
/// yet resolved is actively misleading during solver iteration, where Undef
/// cells are expected transient state. PRD-1 decision D10; the ANGLE gate
/// (PRD 3 leaf γ) adopts it verbatim so the two PRDs' chokepoints behave
/// identically (INV-SF-1), which is only true by construction if there is one
/// sentence rather than one per dimension.
pub(in crate::geometry_ops) fn unresolved_arg_message(
    name: impl std::fmt::Display,
    kind_label: impl std::fmt::Display,
) -> String {
    format!(
        "argument '{}' for {} is unresolved (Undef)",
        name, kind_label
    )
}

/// The SINGLE owner of the GROUP-READ policy, shared by every gated dimension:
/// read a whole named set, diagnose EVERY failing member, hand back the FIRST
/// error.
///
/// Both properties are load-bearing and neither is recoverable from a call
/// site. ALL FAILURES AT ONCE — the member reads are deliberately NOT
/// `?`-chained, because a gated set is written as ONE gesture (`translate(g, 5,
/// 0, 0)`, `arc`'s `start_angle`/`end_angle`), so a bare set is usually bare in
/// EVERY member and short-circuiting would hand the author one arg name per
/// rebuild. FIRST-ERROR-WINS — the returned `Err` is the one the per-slot read
/// order reported, so an `Unresolved` member is never masked by a later
/// `Invalid` one.
///
/// A member is whatever `read` needs to read one slot: a name for the
/// named-arg group readers ([`required_length_args`], [`required_angle_args`]),
/// or a name paired with its already-evaluated component for `scale`'s
/// `factors`. Each member carries everything its read needs, so pairing a value
/// with its name never rests on the order of the reads.
///
/// The slot type `Q` is the reader's: an SI `f64` for the angle and
/// dimensionless groups and `scale`'s factors, a [`Length`] for
/// [`required_lengths`].
pub(in crate::geometry_ops) fn required_args_with<T, Q, const N: usize>(
    members: [T; N],
    read: impl FnMut(T) -> Result<Q, String>,
) -> Result<[Q; N], String> {
    // `map` runs `read` on EVERY member, in slot order, before anything is
    // returned, so no failing member goes undiagnosed.
    let mut results = members.map(read);
    if let Some(first_err) = results.iter_mut().find_map(|r| r.as_mut().err()) {
        return Err(std::mem::take(first_err));
    }
    Ok(results.map(|r| match r {
        Ok(q) => q,
        Err(_) => unreachable!("the first failing member was returned above"),
    }))
}

/// The SINGLE owner of the caller-facing `Err` wording for a LENGTH-semantic
/// argument (decision D9) — previously copy-pasted at six call sites, now
/// minted here and here only, for BOTH arities of the named-arg route
/// ([`required_length_arg`] and [`optional_length_value`]). The `Unresolved`
/// row delegates to [`unresolved_arg_message`], which every gated dimension
/// shares.
fn length_arg_to_result(
    state: LengthArg,
    name: &str,
    kind_label: impl std::fmt::Display + Copy,
) -> Result<Length, String> {
    match state {
        LengthArg::Length(length) => Ok(length),
        LengthArg::Unresolved => Err(unresolved_arg_message(name, kind_label)),
        LengthArg::Invalid => Err(format!(
            "missing or non-Length argument '{}' for {}",
            name, kind_label
        )),
    }
}

/// `Result` adapter over [`eval_named_arg_length`] for a REQUIRED
/// LENGTH-semantic argument: an absent arg is a diagnosed failure.
///
/// See [`optional_length_value`] for the sibling arity, and
/// [`length_arg_to_result`] for the shared wording both inherit.
pub(in crate::geometry_ops) fn required_length_arg(
    name: &str,
    kind_label: impl std::fmt::Display + Copy,
    args: &[(String, reify_ir::CompiledExpr)],
    env: &OpEnv<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<Length, String> {
    length_arg_to_result(
        eval_named_arg_length(
            name,
            kind_label,
            args,
            env,
            diagnostics,
        ),
        name,
        kind_label,
    )
}

/// The OPTIONAL arity of the Contract C length gate: a slot that may be omitted
/// entirely, but is LENGTH-gated the moment it is present.
///
/// `Ok(None)` means ABSENT — no diagnostic, no rejection, and the caller
/// supplies its own documented default (`…?.unwrap_or(default)`). A PRESENT
/// value is classified exactly as [`required_length_arg`] classifies one, and
/// on failure produces the identical `Err` text via the shared
/// [`length_arg_to_result`], so an optional slot is not a second dialect.
///
/// Distinct from the required arity in exactly one respect, and that respect is
/// the whole point: routing an absent optional arg through
/// [`required_length_arg`] would push [`eval_named_arg`]'s "missing required
/// geometry argument" Warning at every call site that legitimately omits it.
///
/// Takes an already-evaluated `Option<&Value>` rather than reading `args`,
/// mirroring [`accept_length_value`]'s position under [`eval_named_arg_length`]:
/// the caller pairs it with [`lookup_named_arg_value`], and one that must also
/// INSPECT the offending value (as `isosurface` does, to hint at the #6313
/// positional misbind) then has it in hand without a second lookup.
///
/// First caller: `isosurface`'s `iso` (task 5755, decision D12).
pub(in crate::geometry_ops) fn optional_length_value(
    name: &str,
    kind_label: impl std::fmt::Display + Copy,
    value: Option<&reify_ir::Value>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<Option<f64>, String> {
    let Some(value) = value else {
        return Ok(None);
    };
    length_arg_to_result(
        accept_length_value(name, kind_label, value, diagnostics),
        name,
        kind_label,
    )
    .map(|length| Some(length.metres()))
}

/// As [`required_length_arg`], re-wrapped as a LENGTH `Value::Scalar`.
///
/// This is the SINGULAR form of the **R7 raw-Value chokepoint**, the named-arg
/// route to a length-semantic `reify_ir::GeometryOp` field that is still a
/// `Value`. It delegates to its group sibling [`required_length_values`] at
/// `N == 1`, so the one `From<Length> for Value` bridge is reached from exactly
/// one site. The fields produced through the two are the pattern spacings
/// (`LinearPattern`/`LinearPattern2D`) and, since task 5744, the modify + sweep
/// MAGNITUDES (`Fillet` radius, `Chamfer` distance, `ChamferAsymmetric`
/// `d1`/`d2`, `Shell` thickness, `Thicken` offset, `ThickenAsymmetric`
/// `above`/`below`, `ZoneSlab` width, `OffsetSolid`/`OffsetSurface`/
/// `OffsetCurve` distance, `Extrude`/`ExtrudeSymmetric` distance, `Pipe`
/// radius). The profile dimensions (`Rectangle`, `Circle`, `Ellipse`) are
/// `Value` fields too, but they do not pass through here: compile/profile.rs
/// reads them through [`required_length_args`] and wraps them with
/// `Value::length` itself, after its sign check.
///
/// The primitive family is no longer produced here. Since kernel-interface θ₁
/// (task 8980) its fields are typed: `Box`..`Torus` and `HalfSpace`'s origin
/// are [`Length`]s, read by [`required_lengths`], [`required_length_arg`] and
/// [`required_length_point3`], and both kernels read `.metres()`.
///
/// For the families that remain here the stored representation is unchanged
/// by the check, and the kernel still reads a dimensioned `Value`. Gating one
/// more such slot is therefore a one-line swap of its `eval_arg` read for one
/// of these two, and it inherits C1's three-state mapping, its wording and its
/// `Undef` handling for free.
///
/// Reach for [`required_length_values`] whenever a builtin has MORE THAN ONE
/// gated slot: this singular form is `?`-chained at its call sites, so a
/// per-field read reports only the first bare dimension.
///
/// DESIGN ALTERNATIVE CONSIDERED AND REJECTED (decision D3, recorded at the
/// implementation site so it is findable from the code rather than only from
/// the PRD): make the IR **typed by construction** — a dimensioned newtype over
/// the length-semantic `Value` fields, so a bare `Real` in a length slot is a
/// COMPILE error in Rust instead of a runtime rejection. That is the ENDGAME
/// and it is strictly stronger than this guard, which can only catch what
/// actually flows through it. It is deliberately NOT built here because it
/// touches 46 `reify-ir` `GeometryOp` fields, both geometry kernels and a
/// 24k-line test module, and because it is best folded into the separate
/// `Real` → `Scalar{DIMENSIONLESS}` unification rather than done twice. See
/// `docs/prds/v0_6/units-length-gate-completion.md` §3 D3. That endgame is
/// now being built family by family under
/// `docs/prds/v0_6/kernel-interface-typed-seam.md` §8, of which θ₁ (task 8980)
/// typed the primitive family.
pub(in crate::geometry_ops) fn required_length_value(
    name: &str,
    kind_label: impl std::fmt::Display + Copy,
    args: &[(String, reify_ir::CompiledExpr)],
    env: &OpEnv<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<reify_ir::Value, String> {
    required_length_values(
        [name],
        kind_label,
        args,
        env,
        diagnostics,
    )
    .map(|[v]| v)
}

/// The SINGLE owner of the caller-facing `Err` wording for an ANGLE-semantic
/// argument — the counterpart of [`length_arg_to_result`]'s `Invalid` row, and
/// minted here for the same reason: it is read by BOTH routes into the gate
/// ([`accept_angle_value`]'s dimension rejection and [`required_angle_arg`]'s
/// missing-arg arm), so a reword that reached only one would fork the two
/// halves of one contract. The `Unresolved` row delegates to
/// [`unresolved_arg_message`], which every gated dimension shares.
fn invalid_angle_message(
    name: impl std::fmt::Display,
    kind_label: impl std::fmt::Display,
) -> String {
    format!("missing or non-Angle argument '{}' for {}", name, kind_label)
}

/// The VALUE-LEVEL core of the ANGLE gate: classify an already-evaluated
/// `Value` as a finite ANGLE, and push the rejection diagnostic when it is not.
///
/// The arm-for-arm counterpart of [`accept_length_value`], sharing the same
/// `accept_arg` classifier, the same `Diagnostic::error(..).with_code(..)`
/// rejection shape and the same `Undef`-is-not-`Invalid` distinction — so an
/// angle rejection and a length rejection differ only where their `ArgSpec`s
/// differ, which is the whole point of contract C1.
///
/// # Why `Result<f64, String>` and not an `AngleArg` three-state enum
///
/// [`LengthArg`] exists to serve the VARIADIC route: a coordinate stream is
/// classified BEFORE any member is known to be the first failure, so reporting
/// every failing member with `Unresolved`-beats-a-later-`Invalid` precedence
/// needs the two failure states kept apart until the whole set is in. ANGLE has
/// no variadic consumer — there is no angle stream and no angle grid, so every
/// angle-bearing position is reached by NAME.
///
/// A builtin with MORE THAN ONE named angle slot does exist — `arc` carries
/// `start_angle` and `end_angle` — and is served by [`required_angle_args`],
/// which gets the same every-member reporting and the same precedence out of
/// first-error-wins over this `Result`, exactly as [`required_length_args`]
/// does over [`required_length_arg`]. That is what makes the three-state enum
/// unnecessary here rather than merely unused: a parallel `AngleArg` whose two
/// failure states no caller ever inspects separately would be shape borrowed
/// from a requirement that does not exist. This is recorded so a later reader
/// does not "restore symmetry" and reintroduce it.
fn accept_angle_value(
    name: impl std::fmt::Display + Copy,
    kind_label: impl std::fmt::Display + Copy,
    value: &reify_ir::Value,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<f64, String> {
    match Angle::accept(value) {
        QuantityAcceptance::Accepted(angle) => Ok(angle.radians()),
        QuantityAcceptance::NonFinite(_) => {
            // CODE-LESS BY CLASS, not by omission: the dimension was ACCEPTED
            // here and only the numeric value is non-finite, so this is a
            // VALUE-domain verdict and INV-SF-6 — "a `DiagnosticCode` on every
            // `ArgSpec`-backed REJECTION" — does not reach it. Byte-identical
            // to `accept_length_value`'s non-finite arm on purpose: if this
            // class is ever given a code, both arms move together.
            diagnostics.push(Diagnostic::warning(format!(
                "argument '{}' for {} evaluated to a non-finite Angle",
                name, kind_label
            )));
            Err(format!(
                "non-finite Angle argument '{}' for {}",
                name, kind_label
            ))
        }
        QuantityAcceptance::Undefined => Err(unresolved_arg_message(name, kind_label)),
        QuantityAcceptance::Rejected(rej) => {
            // SEVERITY: Error, as contract C1 invariant 3 requires, so
            // `reify eval` exits nonzero through the pure severity gate at
            // `reify-cli/src/main.rs` (INV-SF-2). This mirrors
            // `accept_length_value`'s promoted arm rather than β's
            // `resolve_angle_scalar_arg`, which stays a Warning: β added a hint
            // to a PRE-EXISTING reader whose callers continue on `None`, while
            // every caller of this one drops the op.
            diagnostics.push(rej.to_error(&kind_label.to_string(), &name.to_string()));
            Err(invalid_angle_message(name, kind_label))
        }
    }
}

/// The named-arg route into the ANGLE gate, for a REQUIRED angle slot:
/// `rotate` / `rotate_around` / `revolve`'s angle, `arc`'s `start_angle` and
/// `end_angle` (PRD 3 leaf γ), `draft`'s angle (leaf δ) and
/// `circular_pattern`'s (leaf ε).
///
/// The lookup goes through [`eval_named_arg`], so the missing-arg Warning and
/// its anti-cascade contract are INHERITED rather than re-derived — a missing
/// angle produces exactly one Warning and no dimension rejection stacked on it.
///
/// Reach for [`required_angle_args`] whenever a builtin has MORE THAN ONE gated
/// angle slot: this singular form is `?`-chained at its call sites, so a
/// per-slot read reports only the first bare angle.
pub(in crate::geometry_ops) fn required_angle_arg(
    name: &str,
    kind_label: impl std::fmt::Display + Copy,
    args: &[(String, reify_ir::CompiledExpr)],
    env: &OpEnv<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<f64, String> {
    let Some(value) = eval_named_arg(
        name,
        kind_label,
        args,
        env,
        diagnostics,
    ) else {
        // `eval_named_arg` has already named the culprit; adding a dimension
        // rejection here would be the cascade that contract forbids.
        return Err(invalid_angle_message(name, kind_label));
    };
    accept_angle_value(name, kind_label, &value, diagnostics)
}

/// As [`required_angle_arg`], re-wrapped as an ANGLE `Value::Scalar`.
///
/// The ANGLE counterpart of [`required_length_value`], and the R7 raw-`Value`
/// route the angle-bearing `reify_ir::GeometryOp` FIELDS take — `Draft`'s angle
/// (leaf δ) and `CircularPattern`'s (leaf ε). It re-wraps the ACCEPTED SI
/// radians, so the stored representation the kernel reads is unchanged by the
/// check and gating such a slot stays a one-line swap of its `eval_arg` read.
pub(in crate::geometry_ops) fn required_angle_value(
    name: &str,
    kind_label: impl std::fmt::Display + Copy,
    args: &[(String, reify_ir::CompiledExpr)],
    env: &OpEnv<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<reify_ir::Value, String> {
    required_angle_arg(
        name,
        kind_label,
        args,
        env,
        diagnostics,
    )
    .map(reify_ir::Value::angle)
}

/// The GROUP form of [`required_angle_arg`]: read a whole set of named angle
/// slots in one call, under [`required_args_with`]'s every-member /
/// first-error-wins policy.
///
/// Why `arc` needs it (reviewer amendment):
/// `arc(point3(0mm, 0mm, 0mm), 10mm, 0, 90, dir(0, 0, 1))` is written as ONE
/// gesture, so an author who forgot the units on `start_angle` forgot them on
/// `end_angle` too. `?`-chaining two [`required_angle_arg`] calls would hand
/// back one slot name per rebuild — two edit-build cycles for one mistake — and
/// would be inconsistent with `arc` reading its centre and radius before
/// either `?`.
pub(in crate::geometry_ops) fn required_angle_args<const N: usize>(
    names: [&str; N],
    kind_label: impl std::fmt::Display + Copy,
    args: &[(String, reify_ir::CompiledExpr)],
    env: &OpEnv<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<[f64; N], String> {
    required_args_with(names, |name| {
        required_angle_arg(
            name,
            kind_label,
            args,
            env,
            diagnostics,
        )
    })
}

/// The SINGLE owner of the caller-facing `Err` wording for a DIMENSIONLESS
/// argument, read by both [`accept_dimensionless_value`]'s rejection arm and
/// [`required_dimensionless_arg`]'s missing-arg arm, as [`invalid_angle_message`]
/// is for ANGLE.
fn invalid_dimensionless_message(
    name: impl std::fmt::Display,
    kind_label: impl std::fmt::Display,
) -> String {
    format!(
        "missing or non-dimensionless argument '{}' for {}",
        name, kind_label
    )
}

/// The VALUE-LEVEL core of the DIMENSIONLESS gate: classify an evaluated
/// `Value` as a finite plain number (`Real`, `Int` or a dimensionless
/// `Scalar`), and push the rejection diagnostic when it is not.
///
/// The arm-for-arm counterpart of [`accept_angle_value`], differing only in its
/// `ArgSpec`, and returning `Result` rather than a three-state enum for the
/// reason recorded there: no dimensionless position is variadic.
pub(in crate::geometry_ops) fn accept_dimensionless_value(
    name: impl std::fmt::Display + Copy,
    kind_label: impl std::fmt::Display + Copy,
    value: &reify_ir::Value,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<f64, String> {
    use crate::arg_acceptance::{Acceptance, accept_arg, dimensionless_spec};

    match accept_arg(value, &dimensionless_spec()) {
        Acceptance::Accepted(si) if si.is_finite() => Ok(si),
        Acceptance::Accepted(_) => {
            // Code-less by class, as in `accept_angle_value`: the dimension was
            // accepted, so a non-finite value is a value-domain verdict.
            diagnostics.push(Diagnostic::warning(format!(
                "argument '{}' for {} evaluated to a non-finite number",
                name, kind_label
            )));
            Err(format!("non-finite argument '{}' for {}", name, kind_label))
        }
        Acceptance::Undefined => Err(unresolved_arg_message(name, kind_label)),
        Acceptance::Rejected(rej) => {
            diagnostics.push(rej.to_error(&kind_label.to_string(), &name.to_string()));
            Err(invalid_dimensionless_message(name, kind_label))
        }
    }
}

/// The named-arg route into the DIMENSIONLESS gate, for a REQUIRED plain-number
/// slot: `scale`'s factor and the pattern counts. A unit on one is rejected.
///
/// The lookup goes through [`eval_named_arg`], so a missing argument gets its
/// one Warning and no dimension rejection stacked on it.
pub(in crate::geometry_ops) fn required_dimensionless_arg(
    name: &str,
    kind_label: impl std::fmt::Display + Copy,
    args: &[(String, reify_ir::CompiledExpr)],
    env: &OpEnv<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<f64, String> {
    let Some(value) = eval_named_arg(name, kind_label, args, env, diagnostics) else {
        return Err(invalid_dimensionless_message(name, kind_label));
    };
    accept_dimensionless_value(name, kind_label, &value, diagnostics)
}

/// The GROUP form of [`required_length_value`]: read a whole set of
/// length-semantic raw-`Value` fields in one call, diagnosing EVERY failing
/// member, and re-wrap each as a LENGTH `Scalar`.
///
/// This is [`required_lengths`] (the typed group reader) with each member
/// re-wrapped through `From<Length> for Value`, the one Length→Value bridge.
/// [`required_length_value`] is the `N == 1` special case of it, not a second
/// bridge site. It is not the only place a length `Value` field is minted:
/// compile/profile.rs's profile dimensions are wrapped with `Value::length`
/// there, after a sign check (see [`required_length_value`]).
///
/// ALL FAILURES AT ONCE is [`required_lengths`]' guarantee, and it is the
/// reason to read a `Value`-field group through this one call rather than
/// through `?`-chained [`required_length_value`] calls (reviewer amendment,
/// task 5743). Its direct callers are the two-member modify groups,
/// `chamfer_asymmetric`'s `d1`/`d2` and `thicken_asymmetric`'s
/// `above`/`below`. Each pair is written as ONE gesture, so a bare pair is
/// usually bare in both members, and a chained read would hand the author one
/// arg name per rebuild.
pub(in crate::geometry_ops) fn required_length_values<const N: usize>(
    names: [&str; N],
    kind_label: impl std::fmt::Display + Copy,
    args: &[(String, reify_ir::CompiledExpr)],
    env: &OpEnv<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<[reify_ir::Value; N], String> {
    required_lengths(
        names,
        kind_label,
        args,
        env,
        diagnostics,
    )
    .map(|lengths| lengths.map(reify_ir::Value::from))
}

/// Read a GROUP of length-semantic arguments of a scalar-form geometry builtin
/// as LENGTHs, in the given name order, diagnosing EVERY failing member.
///
/// A curve endpoint (`line_segment`'s `x1`/`y1`/`z1`), a displacement
/// (`translate`'s `dx`/`dy`/`dz`, `arbitrary_pattern`'s offset triples) and an
/// independent length group (`helix`'s `radius`/`pitch`/`height`) are alike
/// length-semantic in every member, so each must be a finite LENGTH `Scalar`: a
/// bare/dimensionless member would be silently read as SI **metres** by
/// `Value::as_f64` (the `12` vs `12mm` 1000× hazard). Which positions are
/// routed here is enumerated ONCE, in the `arg_acceptance` module doc.
///
/// ALL FAILURES AT ONCE (reviewer amendment, task 5623) comes from
/// [`required_args_with`], which owns that policy for every gated dimension:
/// each member is read through [`required_length_arg`], pushing its own
/// diagnostic — a `Severity::Error` carrying
/// `DiagnosticCode::DimensionedArgRejected` for a dimension rejection, per
/// [`eval_named_arg_length`]'s table — and only then is the FIRST error
/// returned. Grouping the WHOLE gated set of a builtin into one call (rather
/// than several chained calls) is what makes that guarantee reach every
/// position: three edit-build cycles to fix `translate(g, 5, 0, 0)` collapse to
/// one, six for `line_segment`.
///
/// BORROW ORDERING (the reason this is a free function and not a closure):
/// each call takes `&mut diagnostics`, so the whole group must be read BEFORE
/// the caller declares any closure that captures `diagnostics` mutably for its
/// own lifetime, since an interleaved read would overlap that borrow. Calling this helper first satisfies that ordering by
/// construction instead of by convention at each call site.
///
/// The SI-metres adapter over [`required_lengths`], which does the reading.
pub(in crate::geometry_ops) fn required_length_args<const N: usize>(
    names: [&str; N],
    kind_label: impl std::fmt::Display + Copy,
    args: &[(String, reify_ir::CompiledExpr)],
    env: &OpEnv<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<[f64; N], String> {
    required_lengths(
        names,
        kind_label,
        args,
        env,
        diagnostics,
    )
    .map(|lengths| lengths.map(Length::metres))
}

/// The TYPED group reader every LENGTH group goes through: each named slot is
/// read by [`required_length_arg`] under [`required_args_with`]'s every-member
/// / first-error-wins policy, and comes back as the [`Length`] that
/// `Length::accept` minted. [`required_length_args`] (SI metres) and
/// [`required_length_values`] (LENGTH `Value`s) are thin adapters over it.
pub(in crate::geometry_ops) fn required_lengths<const N: usize>(
    names: [&str; N],
    kind_label: impl std::fmt::Display + Copy,
    args: &[(String, reify_ir::CompiledExpr)],
    env: &OpEnv<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<[Length; N], String> {
    required_args_with(names, |name| {
        required_length_arg(
            name,
            kind_label,
            args,
            env,
            diagnostics,
        )
    })
}

/// Evaluate every positional arg of a variadic builtin to a `Value`, in arg
/// order — the pure half of the variadic read, with no acceptance policy and no
/// diagnostics of its own.
///
/// Splitting eval from acceptance (task 5658) is what lets `nurbs` gate a span
/// it cannot compute until the args are evaluated: its pole span is
/// `2 .. 2 + n_points * 3`, and `n_points` IS one of the args. A single fused
/// helper taking a per-position predicate could not express that ordering.
///
/// The result is POSITIONALLY ALIGNED with `args` — exactly one `Value` per
/// argument, in the same order — which is the invariant every consumer that
/// indexes `args[i]` for a diagnostic name relies on
/// ([`accept_variadic_length_args`], `curve_nurbs_curve`'s phase-1 head loop).
pub(in crate::geometry_ops) fn eval_all_args_to_values(
    args: &[(String, reify_ir::CompiledExpr)],
    env: &OpEnv<'_>,
) -> Vec<reify_ir::Value> {
    args.iter()
        .map(|(_, expr)| env.eval(expr))
        .collect()
}

/// The flat variadic position `flat`, rendered ON DEMAND as the coordinate name
/// an author would recognise: `x1`, `y1`, `z1`, `x2`, … for a 3-D stream, or
/// `x1`, `y1`, `x2`, `y2`, … for a 2-D one.
///
/// The compiler names variadic args positionally (`c0`…`cN`) and those names
/// are inert — `c3` in a diagnostic tells a `.ri` author nothing. This mints
/// the same naming task 5623 established for `line_segment`'s endpoints, so a
/// variadic rejection reads like every other Contract C one.
///
/// The STRIDE is carried as data because the route now serves both widths
/// (task 5661): `interp`/`bezier`/`nurbs` stream 3-D triples, `polygon` streams
/// 2-D vertex PAIRS. A stride-3 renderer applied to pairs would name six
/// positions `x1,y1,z1,x2,y2,z2` — wrong axis letters AND wrong vertex numbers,
/// i.e. a diagnostic that actively misdirects the author. One renderer for both
/// widths also means a reworded name cannot drift between them.
///
/// The stride is a [`Stride`] enum rather than a bare `usize` so that no
/// out-of-range width is REPRESENTABLE. The renderer both indexes and divides
/// by it, so a `0` would panic on divide-by-zero and a `4` would panic indexing
/// past the axis table — and both would fire ONLY on the rejection path, i.e.
/// only once an author already has a broken `.ri` file, which is the worst
/// possible place to discover a stride typo. Deriving the axis letters FROM the
/// variant (`Stride::axes`) also means the letter table and the point width
/// cannot disagree: the stride IS the table's length.
///
/// A `Copy` struct over the index rather than a `String`-returning function,
/// because the gate predicate in [`accept_variadic_length_args`] names EVERY
/// position on EVERY rebuild while only the rejection branches ever read the
/// name. Every variadic consumer is arity-open, so a `String` per position
/// would cost a 500-point spline 1500 heap allocations per solver iteration —
/// and a 500-vertex polygon 1000 — on the fully clean path, where geometry
/// rebuild is the interactive hot path. The `Display` impl defers that
/// `format!` to the branches that actually build a diagnostic or an `Err`.
#[derive(Clone, Copy)]
pub(in crate::geometry_ops) struct CoordName {
    /// Position in the flat coordinate stream, renumbered from the start of the
    /// gated span (see `curve_nurbs_curve`, which offsets by its pole start).
    flat: usize,
    /// How wide one point is in that stream.
    stride: Stride,
}

/// How many coordinates one point occupies in a flat variadic stream, and — by
/// the same token — which axis letters name them. See [`CoordName`] for why
/// this is an enum and not a `usize`.
#[derive(Clone, Copy)]
enum Stride {
    /// A vertex in a plane: `x1, y1, x2, y2, x3, y3, …`.
    Xy,
    /// A point in space: `x1, y1, z1, x2, y2, z2, …`.
    Xyz,
}

impl Stride {
    /// The axis letters, in stream order. The slice LENGTH is the stride, so
    /// the two can never disagree and the modulo below is in bounds by
    /// construction.
    fn axes(self) -> &'static [&'static str] {
        match self {
            Stride::Xy => &["x", "y"],
            Stride::Xyz => &["x", "y", "z"],
        }
    }
}

impl CoordName {
    /// A coordinate in a 3-D stream: `x1, y1, z1, x2, y2, z2, …`.
    pub(in crate::geometry_ops) fn xyz(flat: usize) -> Self {
        Self {
            flat,
            stride: Stride::Xyz,
        }
    }

    /// A coordinate in a 2-D stream: `x1, y1, x2, y2, x3, y3, …`.
    pub(in crate::geometry_ops) fn xy(flat: usize) -> Self {
        Self {
            flat,
            stride: Stride::Xy,
        }
    }
}

impl std::fmt::Display for CoordName {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let axes = self.stride.axes();
        write!(
            f,
            "{}{}",
            axes[self.flat % axes.len()],
            self.flat / axes.len() + 1
        )
    }
}

/// Read an already-evaluated VARIADIC argument list, routing the
/// length-semantic positions through the Contract C chokepoint and leaving the
/// rest on the bare `as_f64` read — the variadic counterpart to
/// [`required_length_args`].
///
/// `gated(i)` returns `Some(`[`CoordName`]`)` for a position that must be a
/// finite LENGTH, and `None` for one that is legitimately dimensionless. The
/// predicate hands back the INDEX to name, not a rendered name, so the fully
/// clean path allocates nothing (see [`CoordName`]).
///
/// Per-arg triage for EVERY consumer of this route — the three variadic curve
/// constructors (task 5658) and `polygon`'s 2-D vertex pairs (task 5661) — is
/// written down HERE, in one place, so task 5752's closure-guard allowlist can
/// lift it verbatim from a single site. A new consumer adds its rows to this
/// table rather than to its own call site; a second location is how the
/// allowlist silently goes stale.
///
/// | builtin   | positions                | class         | justification                          |
/// |-----------|--------------------------|---------------|----------------------------------------|
/// | `interp`  | every arg (`3n`, `n>=2`) | **LENGTH**    | coordinate of a point in space         |
/// | `bezier`  | every arg (`3n`, `n>=2`) | **LENGTH**    | coordinate of a control point          |
/// | `nurbs`   | 0 `degree`               | dimensionless | a polynomial degree, i.e. a count      |
/// | `nurbs`   | 1 `n_points`             | dimensionless | a count                                |
/// | `nurbs`   | `2 .. 2+3n` poles        | **LENGTH**    | coordinate of a control point          |
/// | `nurbs`   | `2+3n .. 2+4n` weights   | dimensionless | rational blending factor               |
/// | `nurbs`   | `2+4n ..` knots          | dimensionless | parameter-space value                  |
/// | `polygon` | every arg (`2n`, `n>=3`) | **LENGTH**    | coordinate of a vertex in the XY plane |
///
/// Corroborated by `docs/reify-stdlib-reference.md`, which already declares the
/// TARGET signatures as `Point<N,Length>` control points with `Real` weights and
/// knots, and polygon's vertices as `Point2<Length>` — this gate makes the flat
/// positional form honour the declared types.
///
/// `polygon` is the SIMPLEST row in the table, and the only 2-D one (hence
/// [`CoordName::xy`]; the curve rows are [`CoordName::xyz`]). It has no
/// dimensionless position at ANY arity — no direction vector, no count, no
/// angle, no weight, no knot — so its gated span is the whole argument list and
/// it needs no per-arity allowlist key, unlike `nurbs`.
///
/// ALL FAILURES AT ONCE, for [`required_length_args`]' reason and by the same
/// mechanism: the positions are deliberately NOT `?`-chained. A coordinate
/// stream is written as one gesture — `interp(0, 0, 0, 10, 0, 0)` — so a bare
/// stream is usually bare in EVERY member, and short-circuiting would hand the
/// author one coordinate name per rebuild. Every position is therefore read
/// (each pushing its own diagnostic — a `Severity::Error` carrying
/// `DiagnosticCode::DimensionedArgRejected` for a GATED position's dimension
/// rejection, since task 5743's promotion sits in the shared
/// [`accept_length_value`]; a `Severity::Warning` for the un-gated non-finite
/// branch) and only then is the FIRST error
/// returned, so an `Unresolved` position cannot be masked by a later `Invalid`
/// one.
///
/// The three `Err` wordings are copied from [`required_length_arg`] and — for
/// the un-gated branch — from the bare variadic reader this route replaced
/// (`eval_all_args_to_f64`, deleted in task 5661 once `profile_polygon` became
/// its last caller), so the caller-facing text stays shared with the named-arg
/// route rather than forking. An `Undefined` position gets
/// the DISTINCT "unresolved (Undef)" message rather than a silent continue
/// (PRD decision D10 / INV-SF-1): during solver iteration an Undef cell is
/// expected transient state, and calling it "missing or non-Length" is
/// actively misleading.
///
/// `args` and `vals` MUST be positionally aligned — `vals[i]` is the evaluation
/// of `args[i]` — because the un-gated branch reads `args[i]` for its diagnostic
/// name. Every caller satisfies that by deriving `vals` from
/// [`eval_all_args_to_values`]`(args, …)`, which is aligned by construction; the
/// `debug_assert_eq!` below is what stops a future caller passing a SLICED or
/// filtered `vals` (plausible — `nurbs` already slices spans out of the RESULT)
/// and silently degrading those diagnostics to an unactionable `arg '?'`.
pub(in crate::geometry_ops) fn accept_variadic_length_args(
    label: &str,
    args: &[(String, reify_ir::CompiledExpr)],
    vals: &[reify_ir::Value],
    gated: &dyn Fn(usize) -> Option<CoordName>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<Vec<f64>, String> {
    debug_assert_eq!(
        args.len(),
        vals.len(),
        "accept_variadic_length_args: args and vals must be positionally aligned"
    );
    let mut out = vec![0.0_f64; vals.len()];
    let mut first_err: Option<String> = None;

    for (i, value) in vals.iter().enumerate() {
        let err = match gated(i) {
            Some(display) => match accept_length_value(display, label, value, diagnostics) {
                LengthArg::Length(length) => {
                    out[i] = length.metres();
                    None
                }
                LengthArg::Unresolved => Some(unresolved_arg_message(display, label)),
                LengthArg::Invalid => Some(format!(
                    "missing or non-Length argument '{}' for {}",
                    display, label
                )),
            },
            // Un-gated: today's bare read, wording and all.
            None => match value.as_f64() {
                Some(f) if f.is_finite() => {
                    out[i] = f;
                    None
                }
                _ => {
                    let name = args.get(i).map_or("?", |(n, _)| n.as_str());
                    diagnostics.push(Diagnostic::warning(format!(
                        "{} arg '{}' is non-finite",
                        label, name
                    )));
                    Some(format!("failed to evaluate all {} args to f64", label))
                }
            },
        };
        // FIRST error wins — same precedence as `required_length_args`.
        if let Some(e) = err
            && first_err.is_none()
        {
            first_err = Some(e);
        }
    }

    match first_err {
        Some(e) => Err(e),
        None => Ok(out),
    }
}

/// Read an already-DECODED 3-component position (`Value::Point` /
/// `Value::Vector`) as three SI metres, routing every component through the
/// Contract C chokepoint — the THIRD route into it, beside the NAMED-ARG route
/// ([`eval_named_arg_length`]) and the VARIADIC one
/// ([`accept_variadic_length_args`]).
///
/// The other two routes gate an *argument list*. This one gates a position that
/// has already been assembled into a composite `Value` by a stdlib producer
/// (`plane_yz(10mm)` → `Value::Plane`, `point3(…)` → `Value::Point`) or by a
/// literal grid (`nurbs_surface`'s control points), and so never passes through
/// an argument-name read at all. That is exactly why it was a BYPASS: a bare
/// `plane_yz(10)` reached the kernel as a **10 SI-metre** plane offset with zero
/// diagnostics while its scalar sibling `mirror(b, 10, 0, 0, 1, 0, 0)` was
/// rejected at `ox`/`oy`/`oz` (task 5745, PRD decision D3).
///
/// Because every component goes through the shared [`accept_length_value`], the
/// rejection wording here is byte-identical to the other two routes BY
/// CONSTRUCTION rather than by convention — `ArgRejection::message` remains the
/// sole owner of the `expects Length` phrasing and the `5mm` migration hint, and
/// the `Severity::Error` + `DiagnosticCode::DimensionedArgRejected` promotion
/// (task 5743) is inherited for free. The `Unresolved` / `Invalid` `Err`
/// wordings are lifted VERBATIM from [`required_length_arg`].
///
/// SCOPE OF "byte-identical": it holds for a given label, and the label is the
/// caller's to choose. The value-form callers pass the decoder `Err` through
/// unwrapped, and each decoder prefixes only its own non-units messages with the
/// label it is given. `geometry_ops::compile::pattern::pattern_mirror` and `pattern_circular` both pass
/// `kind`, whose `Display` is the builtin the author typed, so each value form
/// names that builtin as the builtin's other reads do.
///
/// ALL FAILURES AT ONCE, FIRST error wins — [`required_length_args`]' rule and
/// its mechanism. A position is written as one gesture (`point3(10, 0, 0)`), so
/// a bare one is usually bare in EVERY component; short-circuiting would hand
/// the author one coordinate name per rebuild.
///
/// A wrong SHAPE is deliberately NOT a units rejection: it hands the caller's
/// `shape_err` the diagnostic sink and returns its `String` VERBATIM, minting
/// nothing of its own — so the wording of a shape message, label prefix
/// included, is entirely the caller's.
///
/// `shape_err` takes the sink so that ONE closure owns BOTH halves of a shape
/// rejection — the `Diagnostic` a caller wants the user to see AND the `Err`
/// text — and cannot be forwarded in a form that keeps only half. δ's own three
/// callers push nothing (their outer layer owns the Warning) and so ignore the
/// argument; ζ's `pose::accept_transform_to_arrays` pushes, and before this
/// parameter existed it had to wrap its two-part closure as
/// `|| f(&mut Vec::new())` — which dropped the Warning on the floor the moment
/// this arm became reachable.
///
/// `names` is `[N; 3]` with `N: Display + Copy` rather than `[&str; 3]` so a
/// caller whose names are COMPUTED can hand over lazy renderers instead of
/// eagerly-built `String`s — see [`GridCoordName`], the arity-open grid case.
/// Every `to_string()` sits inside a rejection branch, so the clean path renders
/// nothing.
///
/// # Per-argument triage for every [`accept_length_point3`] position
///
/// Written down HERE, in one place, for the reason
/// [`accept_variadic_length_args`]' table is: task 5752's closure-guard
/// allowlist lifts it verbatim from a single site, and a second location is how
/// an allowlist silently goes stale.
///
/// | site                                   | bound to                  | class         | gated? |
/// |----------------------------------------|---------------------------|---------------|--------|
/// | [`decode_plane`]                       | plane ORIGIN              | **LENGTH**    | yes — a point in space |
/// | [`decode_axis`]                        | axis ORIGIN               | **LENGTH**    | yes — a point in space |
/// | [`required_length_point3_arg`]         | `revolve` axis ORIGIN     | **LENGTH**    | yes — a point in space |
/// | `compile_geometry_op` `SurfaceKind::Nurbs` | control-point grid    | **LENGTH**    | yes — pole POSITIONS, the SURFACE sibling of the curve poles task 5658 gated |
/// | `geometry_ops::compile::pattern::pattern_mirror` | mirror ORIGIN             | **LENGTH**    | yes — a point in space (ι-a, task 9646) |
/// | `geometry_ops::compile::transform::transform_rotate_around` | rotate_around PIVOT       | **LENGTH**    | yes — a point in space (ι-a, task 9646) |
///
/// DIRECTIONS are not rows — the D3 adversary finding's ORIGIN-vs-DIRECTION
/// split (2026-07-28, BINDING). The plane NORMAL, the axis DIRECTION (ε, task
/// 9638), `offset_curve`'s direction (θ-b, task 9645), mirror's normal and
/// rotate/rotate_around's axis (ι-a, task 9646), and the `revolve` /
/// `extrude_infinite` direction (ι-b, task 9647) are each a `Value::Direction`
/// read through [`reify_ir::decode_direction`].
///
/// This is the SI-metres adapter over [`accept_point3_lengths`], which
/// owns the shape check and the per-component gate.
pub(in crate::geometry_ops) fn accept_length_point3<N: std::fmt::Display + Copy>(
    value: &reify_ir::Value,
    names: [N; 3],
    kind_label: impl std::fmt::Display + Copy,
    shape_err: impl FnOnce(&mut Vec<Diagnostic>) -> String,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<[f64; 3], String> {
    accept_point3_lengths(value, names, kind_label, shape_err, diagnostics)
        .map(|point| point.map(Length::metres))
}

/// The TYPED core of [`accept_length_point3`]: the same shape check and the
/// same per-component gate, each component coming back as the [`Length`] that
/// `Length::accept` minted. [`accept_length_point3`] (SI metres) and
/// [`required_length_point3`] are built on it, so there is one acceptance path
/// for a point in space.
fn accept_point3_lengths<N: std::fmt::Display + Copy>(
    value: &reify_ir::Value,
    names: [N; 3],
    kind_label: impl std::fmt::Display + Copy,
    shape_err: impl FnOnce(&mut Vec<Diagnostic>) -> String,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<[Length; 3], String> {
    // SHAPE check: a 3-component `Point` or `Vector`. A mismatch returns the
    // caller's `shape_err` text and mints nothing here: whatever that closure
    // pushes is the whole of it.
    let comps = match value {
        reify_ir::Value::Point(c) | reify_ir::Value::Vector(c) if c.len() == 3 => c,
        _ => return Err(shape_err(diagnostics)),
    };

    // Every component is gated, in order, and the FIRST error wins — the
    // precedence of `required_length_args`: an `Unresolved` member must not be
    // masked by a later `Invalid` one.
    required_args_with([0, 1, 2], |i: usize| {
        let name = names[i];
        match accept_length_value(name, kind_label, &comps[i], diagnostics) {
            LengthArg::Length(length) => Ok(length),
            LengthArg::Unresolved => Err(unresolved_arg_message(name, kind_label)),
            LengthArg::Invalid => Err(format!(
                "missing or non-Length argument '{}' for {}",
                name, kind_label
            )),
        }
    })
}

/// One coordinate of one NurbsSurface control point, rendered ON DEMAND as
/// `control_points[{row}][{col}].{x|y|z}`.
///
/// A pole rejection has to name the exact grid CELL and AXIS to be actionable:
/// "control_points must be a Point3<Length>" over a 20×20 grid tells an author
/// nothing about which of 400 poles to fix. This is the grid-shaped counterpart
/// of [`CoordName`], which names a position in a FLAT variadic stream.
///
/// A `Copy` `Display` newtype rather than an eagerly-built `String`, for
/// [`CoordName`]'s rationale: the control grid is arity-open and is re-read on
/// every solver iteration, while only the rejection branches ever render a name.
/// A `String` per coordinate would cost a 20×20 grid 1200 heap allocations per
/// rebuild on the fully clean path, which is the interactive hot path.
///
/// The axis LETTERS are not spelled here. They are read from
/// [`Stride::axes`] at [`Stride::Xyz`] — the table [`CoordName`]'s own `Display`
/// already renders through — so this file holds exactly ONE `x`/`y`/`z` table and a
/// reword cannot drift the grid renderer away from the stream one. An earlier
/// draft carried a private three-variant `Axis3` enum with its own `letter()`;
/// that made three independent spellings of `x|y|z` inside one crate (this one,
/// `Stride::axes`, and `selector_vocabulary_v2::Axis::as_byte`), which is
/// precisely the drift [`CoordName`]'s doc argues against. Reusing
/// `selector_vocabulary_v2::Axis` instead was considered and NOT taken: it is a
/// SELECTOR-VOCABULARY token (it parses the `x`/`y`/`z` words an author writes
/// in a selector expression) and giving it a diagnostic-rendering method would
/// couple two unrelated vocabularies; it also lives outside this task's file
/// scope. Deriving from [`Stride`] keeps the reuse inside the module that owns
/// the concern.
#[derive(Clone, Copy)]
pub(in crate::geometry_ops) struct GridCoordName {
    /// Row index into the control-point grid (the `u` direction).
    row: usize,
    /// Column index within that row (the `v` direction).
    col: usize,
    /// Which of the point's three coordinates this names, as an index into
    /// [`Stride::Xyz`]'s axis table.
    ///
    /// In bounds BY CONSTRUCTION: the field is private and the only ways to
    /// mint a `GridCoordName` are the three constructors below, which hard-code
    /// `0`/`1`/`2`. That is the same guarantee the discarded `Axis3` enum gave —
    /// an out-of-range axis is unreachable — bought here without a second
    /// letter table, which matters because the renderer runs only once an
    /// author already has a broken `.ri` file, the worst possible place to
    /// discover an index typo.
    axis: usize,
}

impl GridCoordName {
    /// The X coordinate of the pole at `[row][col]`.
    pub(in crate::geometry_ops) fn x(row: usize, col: usize) -> Self {
        Self { row, col, axis: 0 }
    }

    /// The Y coordinate of the pole at `[row][col]`.
    pub(in crate::geometry_ops) fn y(row: usize, col: usize) -> Self {
        Self { row, col, axis: 1 }
    }

    /// The Z coordinate of the pole at `[row][col]`.
    pub(in crate::geometry_ops) fn z(row: usize, col: usize) -> Self {
        Self { row, col, axis: 2 }
    }
}

impl std::fmt::Display for GridCoordName {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "control_points[{}][{}].{}",
            self.row,
            self.col,
            Stride::Xyz.axes()[self.axis]
        )
    }
}

/// A decoder's OWN failure (wrong variant, wrong shape, degenerate vector), led
/// by the label of the builtin it decodes for: `mirror: expected a Plane value,
/// got …`.
///
/// The one home of that prefix. A units rejection never passes through here:
/// [`accept_length_point3`] renders it already naming the label
/// (`missing or non-Length argument 'ox' for mirror`), so prefixing it as well
/// would print the builtin twice.
pub(in crate::geometry_ops) fn labelled(kind_label: impl std::fmt::Display, failure: impl std::fmt::Display) -> String {
    format!("{kind_label}: {failure}")
}

/// Decode a [`Value::Plane`](reify_ir::Value::Plane) into `(origin, unit_normal)` — an SI metre triple
/// and a dimensionless unit vector, returned as `([f64; 3], [f64; 3])`.
///
/// The two halves are governed by DIFFERENT rules, which is the whole content of
/// this decoder after task 5745:
///
/// - the ORIGIN is a POINT IN SPACE and is LENGTH-gated through
///   [`accept_length_point3`], the decoded-value route into the Contract C
///   chokepoint. Its components must be LENGTH-dimensioned `Scalar`s; a bare
///   `Real`/`Int` or a wrong-dimension `Scalar` is rejected under the names
///   `ox`/`oy`/`oz`, which [`decode_axis`] also uses, in the SAME
///   `ArgRejection::message` wording. Until δ
///   this route BYPASSED that gate entirely: `mirror(b, plane_yz(10))` reached
///   the kernel as a 10 SI-**metre** plane offset with zero diagnostics while
///   its then-current scalar sibling `mirror(b, 10, 0, 0, 1, 0, 0)` was
///   rejected — the 1000× hazard arriving through the route an author is most
///   likely to take (PRD decision D3);
/// - the NORMAL is a `Value::Direction`, read through
///   [`reify_ir::decode_direction`] (ε, task 9638). A Direction is
///   dimensionless by type and unit by construction, so there is neither a
///   units gate nor a normalisation or degeneracy branch here. This is the D3
///   ORIGIN-vs-DIRECTION split (2026-07-28, BINDING), the same split already
///   drawn between `ox`/`oy`/`oz` and `nx`/`ny`/`nz` in the scalar form.
///
/// # Returns
/// - `Ok((origin, unit_normal))` — origin in metres, normal dimensionless unit vector.
/// - `Err(message)` — for any of:
///   - wrong value variant (not `Value::Plane`), including `Value::Undef`;
///   - an origin component that is a bare `Real`/`Int` or a wrong-dimension
///     `Scalar` — one `Severity::Error` carrying
///     [`reify_core::DiagnosticCode::DimensionedArgRejected`] per offending
///     component (ALL THREE in one build, FIRST error returned);
///   - an origin component that is a NON-FINITE LENGTH `Scalar` (NaN / ±inf) —
///     one `Severity::Warning`, with NO code. This row is deliberately NOT the
///     one above, for [`eval_named_arg_length`]'s reason: `accept_arg` ACCEPTED
///     the value (it IS a Length, merely NaN/±inf), so it produced no
///     `ArgRejection` and there is nothing to hang a dimension code on; its
///     promotion is tracked as task 6157's severity residual rather than
///     smuggled in here. δ DID move this input's behaviour — pre-δ
///     `point3_components` filtered non-finite through `as_f64` and it landed
///     on the SHAPE message below with no diagnostic at all, whereas it now
///     reads "missing or non-Length argument 'ox' for {kind}" beside that one
///     Warning (pinned by
///     `decode_plane_non_finite_length_origin_warns_without_a_code`);
///   - an origin of the wrong SHAPE (not a 3-component `Point`/`Vector`) —
///     its pre-δ wording behind the `kind_label` prefix, and no diagnostic,
///     because a wrong shape is not a units rejection;
///   - a normal that is not a `Value::Direction` — `decode_direction`'s own
///     message behind `{kind_label}: Plane normal: `, ending in the shared
///     `dir(..)` migration hint, and no diagnostic.
///
/// # Visibility
/// `pub(crate)` — co-located with the mirror/circular_pattern eval consumers
/// and available to sibling modules in `reify-eval`.  Widened to `pub` only
/// when a cross-crate consumer lands (task 3465, design open).
pub(in crate::geometry_ops) fn decode_plane(
    value: &reify_ir::Value,
    kind_label: impl std::fmt::Display + Copy,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<([f64; 3], [f64; 3]), String> {
    let (origin_val, normal_val) = match value {
        reify_ir::Value::Plane { origin, normal } => (origin.as_ref(), normal.as_ref()),
        other => {
            return Err(labelled(
                kind_label,
                format_args!("expected a Plane value, got {other}"),
            ));
        }
    };
    // The plane ORIGIN is a point in space — LENGTH-gated. A wrong-arity origin
    // is no units rejection, so `accept_length_point3` returns this `shape_err`
    // unchanged.
    let origin_arr = accept_length_point3(
        origin_val,
        ["ox", "oy", "oz"],
        kind_label,
        |_| {
            labelled(
                kind_label,
                "Plane origin is not a valid 3-component numeric Point/Vector",
            )
        },
        diagnostics,
    )?;
    let unit_normal = decode_direction(normal_val)
        .map_err(|e| labelled(kind_label, format_args!("Plane normal: {e}")))?;
    Ok((origin_arr, unit_normal.components()))
}

/// Decode a [`Value::Axis`](reify_ir::Value::Axis) into `(origin, unit_direction)` — an SI metre triple
/// and a dimensionless unit vector, returned as `([f64; 3], [f64; 3])`.
///
/// The ORIGIN-vs-DIRECTION split is [`decode_plane`]'s, for the same reasons and
/// through the same helpers (task 5745):
///
/// - the ORIGIN is a POINT IN SPACE, LENGTH-gated through
///   [`accept_length_point3`] under the `ox`/`oy`/`oz` names the retired
///   SCALAR form of `circular_pattern` used from task 5350 until
///   direction-typing ι-c made this Axis route its only one. Until δ this route
///   bypassed that gate: `circular_pattern(b, axis_z(point3(12, 0, 0)), …)` placed the
///   rotation axis 12 SI **metres** out with zero diagnostics — 1000× a
///   plausible 12 mm offset, and the scalar form's headline defect arriving
///   through a different door;
/// - the DIRECTION is a `Value::Direction`, read through
///   [`reify_ir::decode_direction`] (ε, task 9638): dimensionless by type and
///   unit by construction, as the retired scalar form's un-gated `ax`/`ay`/`az`
///   were.
///   D3 adversary finding, 2026-07-28, BINDING.
///
/// # Returns
/// - `Ok((origin, unit_direction))` — origin in metres, direction a
///   dimensionless unit vector.
/// - `Err(message)` — for any of:
///   - wrong value variant (not `Value::Axis`), including `Value::Undef`;
///   - an origin component that is a bare `Real`/`Int` or a wrong-dimension
///     `Scalar` — one `Severity::Error` carrying
///     [`reify_core::DiagnosticCode::DimensionedArgRejected`] per offending
///     component (ALL THREE in one build, FIRST error returned);
///   - an origin component that is a NON-FINITE LENGTH `Scalar` (NaN / ±inf) —
///     one `Severity::Warning`, with NO code, for exactly [`decode_plane`]'s
///     reason and with exactly its pre-δ delta (the SHAPE message and silence
///     become the units `Err` plus one Warning); pinned by
///     `decode_axis_non_finite_length_origin_warns_without_a_code`;
///   - an origin of the wrong SHAPE (not a 3-component `Point`/`Vector`) —
///     its pre-δ wording behind the `kind_label` prefix, and no diagnostic;
///   - a direction that is not a `Value::Direction` — `decode_direction`'s own
///     message behind `{kind_label}: Axis direction: `, ending in the shared
///     `dir(..)` migration hint, and no diagnostic.
///
/// The single canonical decode surface for Axis values (task η, design
/// decision A).
///
/// # Visibility
/// `pub(crate)` — widened to `pub` only when a cross-crate consumer lands
/// (task 3465, design open).
pub(in crate::geometry_ops) fn decode_axis(
    value: &reify_ir::Value,
    kind_label: impl std::fmt::Display + Copy,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<([f64; 3], [f64; 3]), String> {
    let (origin_val, dir_val) = match value {
        reify_ir::Value::Axis { origin, direction } => (origin.as_ref(), direction.as_ref()),
        other => {
            return Err(labelled(
                kind_label,
                format_args!("expected an Axis value, got {other}"),
            ));
        }
    };
    // The axis ORIGIN is a point in space — LENGTH-gated; a wrong-shape origin
    // comes back as this `shape_err`, unchanged.
    let origin_arr = accept_length_point3(
        origin_val,
        ["ox", "oy", "oz"],
        kind_label,
        |_| {
            labelled(
                kind_label,
                "Axis origin is not a valid 3-component numeric Point/Vector",
            )
        },
        diagnostics,
    )?;
    let unit_dir = decode_direction(dir_val)
        .map_err(|e| labelled(kind_label, format_args!("Axis direction: {e}")))?;
    Ok((origin_arr, unit_dir.components()))
}

/// Read a REQUIRED named argument that must be RESOLVED before it can be
/// decoded: the one owner of the missing-arg and Undef policy for the typed
/// composite readers ([`required_direction_arg`],
/// [`required_length_point3_arg`], and `revolve`'s Axis form ahead of
/// [`decode_axis`]).
///
/// An absent argument takes [`eval_named_arg`]'s missing-arg Warning. An Undef
/// value takes the shared unresolved sentence (PRD-1 D10), because a transient
/// solver Undef, or a degenerate `dir(0, 0, 0)` cell, is not the author's
/// mistake to fix; it pushes no diagnostic of its own.
pub(in crate::geometry_ops) fn required_resolved_arg(
    name: &str,
    kind_label: impl std::fmt::Display + Copy,
    args: &[(String, reify_ir::CompiledExpr)],
    env: &OpEnv<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<reify_ir::Value, String> {
    let value = eval_named_arg(
        name,
        kind_label,
        args,
        env,
        diagnostics,
    )
    .ok_or_else(|| format!("missing required argument '{name}' for {kind_label}"))?;
    if matches!(value, reify_ir::Value::Undef) {
        return Err(unresolved_arg_message(name, kind_label));
    }
    Ok(value)
}

/// Read a REQUIRED `Direction`-typed named argument (`dir(x, y, z)`) —
/// `rotate`/`rotate_around`'s `axis`, `mirror`'s `normal`, the `revolve` /
/// `extrude_infinite` `direction` — through [`reify_ir::decode_direction`],
/// the one direction reader.
///
/// The argument-list sibling of [`decode_plane`]'s and [`decode_axis`]'s
/// direction halves. A Direction is dimensionless by type and unit by
/// construction, so there is no units gate and no normalisation here.
///
/// Absent and Undef follow [`required_resolved_arg`]. Any other non-Direction
/// value takes [`decode_direction`]'s message behind `{kind_label}: {name}: `,
/// which ends in the `dir(x, y, z)` hint, and pushes no diagnostic.
///
/// Not θ-b's `resolve_direction_arg`: that is the selector path's quiet
/// reader, which degrades to `None` with a Warning, while a failure here must
/// drop the op.
pub(in crate::geometry_ops) fn required_direction_arg(
    name: &str,
    kind_label: impl std::fmt::Display + Copy,
    args: &[(String, reify_ir::CompiledExpr)],
    env: &OpEnv<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<UnitVec3, String> {
    let value = required_resolved_arg(
        name,
        kind_label,
        args,
        env,
        diagnostics,
    )?;
    decode_direction(&value).map_err(|e| labelled(kind_label, format_args!("{name}: {e}")))
}

/// Read a REQUIRED point-in-space named argument (`point3(x, y, z)`) as three
/// SI metres, LENGTH-gated per component through [`accept_length_point3`].
///
/// `component_names` name the three components in a rejection, so a caller
/// can keep the wording its scalar form used (`revolve` passes
/// `ox`/`oy`/`oz`) or name them `{arg}.x|y|z` (`mirror`'s `origin`,
/// `rotate_around`'s `pivot` — the `translation.x|y|z` precedent of
/// `pose::accept_transform_to_arrays`).
///
/// # Returns
/// - `Ok(metres)`.
/// - `Err(message)` — for any of:
///   - an absent argument or a `Value::Undef` — per [`required_resolved_arg`];
///   - a component that is not a finite LENGTH — [`accept_length_point3`]'s
///     per-component rejection, every component diagnosed, FIRST error
///     returned;
///   - a wrong SHAPE (not a 3-component `Point`/`Vector`) — a labelled shape
///     message and no diagnostic, because a wrong shape is not a units
///     rejection.
///
/// This is the SI-metres adapter over [`required_length_point3`].
#[allow(clippy::too_many_arguments)]
pub(in crate::geometry_ops) fn required_length_point3_arg<N: std::fmt::Display + Copy>(
    name: &str,
    component_names: [N; 3],
    kind_label: impl std::fmt::Display + Copy,
    args: &[(String, reify_ir::CompiledExpr)],
    env: &OpEnv<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<[f64; 3], String> {
    required_length_point3(name, component_names, kind_label, args, env, diagnostics)
        .map(|point| point.map(Length::metres))
}

/// The TYPED sibling of [`required_length_point3_arg`]: the same read and the
/// same rejections, each component coming back as a [`Length`] through
/// [`accept_point3_lengths`].
pub(in crate::geometry_ops) fn required_length_point3<N: std::fmt::Display + Copy>(
    name: &str,
    component_names: [N; 3],
    kind_label: impl std::fmt::Display + Copy,
    args: &[(String, reify_ir::CompiledExpr)],
    env: &OpEnv<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<[Length; 3], String> {
    let value = required_resolved_arg(
        name,
        kind_label,
        args,
        env,
        diagnostics,
    )?;
    accept_point3_lengths(
        &value,
        component_names,
        kind_label,
        |_| {
            labelled(
                kind_label,
                format_args!("'{name}' is not a valid 3-component numeric Point/Vector"),
            )
        },
        diagnostics,
    )
}

#[cfg(test)]
mod tests;
