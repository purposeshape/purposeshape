//! Positional call-argument resolution over a `ValueMap`
//! (selector-resolution-factoring β, task 8748).
//!
//! The `resolve_*_arg` family reads one positional argument of a selector,
//! query or kinematic call: a `ValueRef` cell or an inline expression,
//! checked for shape and dimension, with a labelled warning naming what
//! was found when it does not fit.

use std::collections::HashMap;

use reify_core::Diagnostic;
use reify_ir::{GeometryHandleId, KernelHandle, UnitVec3, decode_direction};

/// Resolve a kinematic body-id arg (the `id_a` / `id_b` positionals of
/// `interferes_with` / `min_clearance`) to its `i64` value, emitting a
/// `Severity::Warning` when the caller passes a defined-but-wrong value.
///
/// Evaluate-then-accept (task ε): the arg expr is EVALUATED against `values`
/// (via [`eval_arg_value`]) and the resulting `Value` classified. A `ValueRef →
/// Value::Int` cell (the common `let id_a = …` form) reads the cell (now an
/// owned clone; see [`eval_arg_value`]) — functionally identical to the prior
/// `values.get(id)` path — while an inline integer expression now EVALUATES
/// rather than falling through to a silent `None`. The
/// γ-style "non-`ValueRef` shape → silent fall-through" contract is gone.
///
/// | evaluated arg value                              | return    | diagnostic?     |
/// |--------------------------------------------------|-----------|-----------------|
/// | `Value::Undef` (missing/Undef cell, user-fn arg) | `None`    | no — quiet      |
/// | `Value::Int(n)`                                  | `Some(n)` | no              |
/// | any other defined value (Real, Scalar, …)        | `None`    | yes — 1 Warning |
pub(in crate::geometry_ops) fn resolve_int_value_ref(
    expr: &reify_ir::CompiledExpr,
    values: &reify_ir::ValueMap,
    builtin: &str,
    arg_name: &str,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<i64> {
    use crate::arg_acceptance::ArgRejection;

    let value = eval_arg_value(expr, values);

    match value {
        // Quiet degradation: an Undef value (missing cell, or a user-fn/meta arg
        // the local ctx can't evaluate) returns None with no diagnostic —
        // behaviourally identical to the prior `values.get(id)` fall-through.
        reify_ir::Value::Undef => None,
        reify_ir::Value::Int(n) => Some(n),
        // Defined-but-wrong (non-Int): emit exactly one Warning naming
        // builtin/arg/Int/got (byte-uniform wording with the density / point /
        // vec3 / range paths).
        other => {
            diagnostics.push(Diagnostic::warning(
                ArgRejection {
                    got: int_got_label(&other),
                    expected: "Int",
                    migration_hint: None,
                }
                .message(builtin, arg_name),
            ));
            None
        }
    }
}

/// Short human-readable label for a `Value` that failed Int classification,
/// used as the `got` field of the rejection diagnostic (task ε).
fn int_got_label(value: &reify_ir::Value) -> String {
    match value {
        reify_ir::Value::Real(_) => "Real".to_string(),
        reify_ir::Value::Scalar { dimension, .. } => dimension.diagnostic_scalar_label(),
        reify_ir::Value::Bool(_) => "Bool".to_string(),
        reify_ir::Value::String(_) => "String".to_string(),
        reify_ir::Value::Vector(_) => "Vector".to_string(),
        reify_ir::Value::Point(_) => "Point".to_string(),
        _ => "non-Int value".to_string(),
    }
}

/// Short label for a `Value` that failed `Point<Length>` classification, used
/// as the `got` field of the rejection diagnostic (task ε). A `Value::Point` is
/// distinguished by wrong arity vs. carrying a wrong-dimension / non-Scalar
/// component, so the Warning names what actually went wrong; any other value is
/// labelled by its kind.
fn point3_got_label(value: &reify_ir::Value) -> String {
    match value {
        reify_ir::Value::Point(items) if items.len() != 3 => {
            format!("Point of {} components", items.len())
        }
        reify_ir::Value::Point(_) => "Point with a non-Length or non-Scalar component".to_string(),
        reify_ir::Value::Real(_) => "Real".to_string(),
        reify_ir::Value::Scalar { dimension, .. } => dimension.diagnostic_scalar_label(),
        reify_ir::Value::Bool(_) => "Bool".to_string(),
        reify_ir::Value::Int(_) => "Int".to_string(),
        reify_ir::Value::Vector(_) => "Vector".to_string(),
        _ => "non-Point value".to_string(),
    }
}

/// Resolve a 3-component point arg to its `[f64; 3]` SI-metre components,
/// emitting a `Severity::Warning` when the caller passes a defined-but-wrong
/// value.
///
/// Evaluate-then-accept (task ε): the arg expr is EVALUATED against `values`
/// (via [`eval_arg_value`]) and the resulting `Value` classified. A `ValueRef →
/// Value::Point` cell (the common let-bound `let p = point3(x, y, z)` form)
/// reads the cell (now an owned clone; see [`eval_arg_value`]) — functionally
/// identical to the prior `values.get(id)` path — while an inline point
/// expression now EVALUATES rather than falling through to a silent `None`. The value must be a `Value::Point` of exactly three
/// LENGTH-dimensioned `Value::Scalar` components: the cell type is fixed at
/// `Type::Point<Length>` by the compile-time wiring in `expr.rs`, so a
/// well-formed Scalar component MUST carry `DimensionVector::LENGTH` — a
/// wrong-dimensioned Scalar slipping through would be silently reinterpreted as
/// metres at the kernel boundary, so a `debug_assert` surfaces the violation in
/// tests; in release we fall through to the rejection path rather than feed the
/// kernel garbage.
///
/// | evaluated arg value                                   | return       | diagnostic?     |
/// |-------------------------------------------------------|--------------|-----------------|
/// | `Value::Undef` (missing/Undef cell, user-fn arg)      | `None`       | no — quiet      |
/// | `Value::Point` of 3 LENGTH `Scalar`s                  | `Some([..])` | no              |
/// | non-Point, wrong arity, or non-LENGTH/non-Scalar comp | `None`       | yes — 1 Warning |
pub(in crate::geometry_ops) fn resolve_point3_length_arg(
    expr: &reify_ir::CompiledExpr,
    values: &reify_ir::ValueMap,
    builtin: &str,
    arg_name: &str,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<[f64; 3]> {
    use crate::arg_acceptance::ArgRejection;

    let value = eval_arg_value(expr, values);

    // Quiet degradation: an Undef value (missing cell, or a user-fn/meta arg the
    // local ctx can't evaluate) returns None with no diagnostic — behaviourally
    // identical to the prior `values.get(id)?` fall-through for a missing cell.
    if matches!(value, reify_ir::Value::Undef) {
        return None;
    }

    // A Value::Point of exactly three LENGTH-dimensioned Scalars resolves to its
    // SI-metre components (the `debug_assert` + LENGTH check is preserved from
    // the prior ValueRef path).
    let as_point3 = |v: &reify_ir::Value| -> Option<[f64; 3]> {
        let components = match v {
            reify_ir::Value::Point(items) if items.len() == 3 => items,
            _ => return None,
        };
        let mut out = [0.0_f64; 3];
        for (i, comp) in components.iter().enumerate() {
            match comp {
                reify_ir::Value::Scalar {
                    si_value,
                    dimension,
                } => {
                    debug_assert!(
                        *dimension == reify_core::DimensionVector::LENGTH,
                        "resolve_point3_length_arg: expected LENGTH-dimensioned Scalar, \
                         got dimension {:?} (si_value={}); cell type is Point<Length> per \
                         compile-time wiring in expr.rs",
                        dimension,
                        si_value
                    );
                    if *dimension != reify_core::DimensionVector::LENGTH {
                        return None;
                    }
                    out[i] = *si_value;
                }
                _ => return None,
            }
        }
        Some(out)
    };
    if let Some(components) = as_point3(&value) {
        return Some(components);
    }

    // Defined-but-wrong (non-Point, wrong arity, or non-LENGTH/non-Scalar
    // component): emit exactly one Warning naming builtin/arg/Point<Length>/got
    // (byte-uniform wording with the density / vec3 / range paths).
    diagnostics.push(Diagnostic::warning(
        ArgRejection {
            got: point3_got_label(&value),
            expected: "Point<Length>",
            migration_hint: None,
        }
        .message(builtin, arg_name),
    ));
    None
}

/// Evaluate an argument `CompiledExpr` against the `ValueMap` with a LOCAL
/// context (no user-defined functions, no meta block) — the evaluate-then-accept
/// mechanism shared by the task ε (4492) owned-arg resolvers.
///
/// A `ValueRef` resolves via `get_or_undef`, preserving quiet degradation for a
/// missing or `Value::Undef` cell. The resulting `Value` is *behaviourally*
/// identical to what the prior `values.get(id)` shape-match produced, with one
/// nuance: `eval_expr` returns an OWNED `Value` (`get_or_undef` clones the cell)
/// where the prior path borrowed, so a Point/Vector/Range cell now incurs one
/// `Vec<Scalar>` clone per resolve. The cost is negligible against the kernel
/// round-trips these dispatchers perform. Inline literals, field-access, and
/// range/vector/arithmetic constructors now EVALUATE rather than falling through
/// to a silent `None`.
///
/// User-defined-function-call / meta-block args in these positions evaluate to
/// `Value::Undef` → quiet `None`, consistent with the degradation contract: the
/// selector/kinematic/ad-hoc dispatch fns that own these args do not carry
/// an `OpEnv` (only `compile_geometry_op_in`'s per-op functions do), so the local
/// `EvalContext::new(values, &[])` is faithful to PRD decision 10's load-bearing
/// intent ("evaluate the arg expr against the `ValueMap`"). See task ε design
/// decision 1.
///
/// The local `EvalContext` carries no diagnostics sink (`diagnostics: None`), so
/// any RUNTIME diagnostic `eval_expr` might emit while evaluating an inline arg
/// expression (e.g. a field-OOB or undef-builtin warning) is intentionally
/// dropped here — the v0.1 arg shapes these resolvers accept (scalars, points,
/// vec3, ranges, strings, ints) do not trigger such diagnostics. A future arg
/// form that did would need a `with_runtime_diagnostics` sink drained into the
/// caller's `diagnostics` vec.
fn eval_arg_value(expr: &reify_ir::CompiledExpr, values: &reify_ir::ValueMap) -> reify_ir::Value {
    reify_expr::eval_expr(expr, &reify_expr::EvalContext::new(values, &[]))
}

/// Resolve the `density` argument of `center_of_mass` and `moment_of_inertia`
/// to a raw `f64` (SI kg/m³), emitting a `Severity::Warning` when the caller
/// passes a defined-but-wrong type.
///
/// Contract A (task 4486 γ) + evaluate-then-accept (task 4492 ε): the arg expr
/// is EVALUATED against `values` (via [`eval_arg_value`]) and the resulting
/// `Value` classified by [`crate::arg_acceptance::accept_arg`] with
/// [`crate::arg_acceptance::density_spec`]. Inline / computed density
/// expressions (e.g. `moment_of_inertia(b, 7850kg/m^3)`) now WORK — the γ
/// "must be bound to a let / not yet supported" fall-through is gone.
///
/// | evaluated arg value                           | return       | diagnostic pushed?        |
/// |-----------------------------------------------|--------------|---------------------------|
/// | `Value::Undef` (missing/Undef cell, or a      | `None`       | no — quiet degradation    |
/// |   user-fn/meta arg the local ctx can't eval)  |              |                           |
/// | `Value::Scalar{MASS_DENSITY,v}` (inline lit,  | `Some(v)`    | no                        |
/// |   `ValueRef`, field-access, or arithmetic)    |              |                           |
/// | bare `Value::Real`, dimensionless/wrong-dim   | `None`       | yes — `Severity::Warning` |
/// |   `Value::Scalar`, or any non-numeric `Value` |              | naming `density` + hint   |
pub(in crate::geometry_ops) fn resolve_density_arg(
    expr: &reify_ir::CompiledExpr,
    values: &reify_ir::ValueMap,
    helper_name: &str,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<f64> {
    use crate::arg_acceptance::{Acceptance, accept_arg, density_spec};

    let value = eval_arg_value(expr, values);

    match accept_arg(&value, &density_spec()) {
        Acceptance::Accepted(si) => Some(si),
        Acceptance::Undefined => None,
        Acceptance::Rejected(rej) => {
            // Contract A. Same shared code as the LENGTH chokepoint (INV-SF-6),
            // deliberately still `Severity::Warning` — see `resolve_spec_arg`.
            diagnostics.push(
                Diagnostic::warning(rej.message(helper_name, "density"))
                    .with_code(reify_core::DiagnosticCode::DimensionedArgRejected),
            );
            None
        }
    }
}

/// Read a direction arg (the `dir` / `axis` of the directional selectors and
/// `angle`'s operands) as the [`UnitVec3`] of a `Value::Direction`
/// (direction-typing θ-b, PRD C3).
///
/// The arg expr is EVALUATED against `values` (via [`eval_arg_value`]) and the
/// result read by [`decode_direction`], the one direction reader:
///
/// | evaluated arg value                              | return           | diagnostic?     |
/// |--------------------------------------------------|------------------|-----------------|
/// | `Value::Undef` (missing/Undef cell, user-fn arg) | `None`           | no — quiet      |
/// | `Value::Direction`                               | `Some(UnitVec3)` | no              |
/// | anything else, a raw `Value::Vector` included    | `None`           | yes — 1 Warning |
///
/// The Warning carries `decode_direction`'s own message, so it ends with the
/// migration hint "write dir(x, y, z)". It is a Warning, not an Error: the
/// static `ArgTypeMismatch` slot is the loud path, and this arm is reached only
/// through gradual types.
pub(in crate::geometry_ops) fn resolve_direction_arg(
    expr: &reify_ir::CompiledExpr,
    values: &reify_ir::ValueMap,
    builtin: &str,
    arg_name: &str,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<UnitVec3> {
    let value = eval_arg_value(expr, values);
    if matches!(value, reify_ir::Value::Undef) {
        return None;
    }
    match decode_direction(&value) {
        Ok(direction) => Some(direction),
        Err(err) => {
            diagnostics.push(Diagnostic::warning(format!(
                "{builtin}: {arg_name} argument: {err}"
            )));
            None
        }
    }
}

/// Shared evaluate-then-accept core for the SCALAR-dimension owned args
/// (task ε): EVALUATE `expr` against `values` (via [`eval_arg_value`]) and
/// classify the resulting `Value` against `spec`. `Value::Undef` degrades
/// quietly to `None`; a defined-but-wrong value pushes exactly one
/// `Severity::Warning` (built from the rejection + `builtin`/`arg_name` labels,
/// byte-uniform with the density path) and returns `None`.
///
/// Taking the whole [`crate::arg_acceptance::ArgSpec`] — rather than a
/// dimension + type name, with the hint hard-wired to `None` — is what lets
/// [`resolve_length_scalar_arg`] share the ONE canonical `length_spec()` with
/// the pattern/mirror chokepoint `named::eval_named_arg_length`, so both LENGTH
/// rejection paths emit identical text (task 5214 amendment). PRD 3 leaf β
/// made [`resolve_angle_scalar_arg`] share `angle_spec()` the same way, so
/// BOTH readers now name a canonical spec and neither can mint its own wording.
fn resolve_spec_arg(
    expr: &reify_ir::CompiledExpr,
    values: &reify_ir::ValueMap,
    spec: &crate::arg_acceptance::ArgSpec,
    builtin: &str,
    arg_name: &str,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<f64> {
    use crate::arg_acceptance::{Acceptance, accept_arg};

    let value = eval_arg_value(expr, values);
    match accept_arg(&value, spec) {
        Acceptance::Accepted(si) => Some(si),
        Acceptance::Undefined => None,
        Acceptance::Rejected(rej) => {
            // SEVERITY SPLIT — deliberate, and the reason is load-bearing
            // (task 5743, units-length β / decision D9).
            //
            // This emit gains the shared `DimensionedArgRejected` code so
            // INV-SF-6 holds everywhere an `ArgSpec` rejection is emitted, but
            // KEEPS `Severity::Warning`, unlike the promoted chokepoint at
            // `eval_named_arg_length` (which returns a hard `Err` that drops the
            // op). The difference is in kind, not in taste: this helper returns
            // `Option<f64>` and its callers CONTINUE on `None` with no paired
            // op-compile Error, so promoting it would flip `reify eval` from exit
            // 0 to exit 1 for `edges_at_height` z/tol, `geo_equiv` tol,
            // `faces_by_normal` tol (an ANGLE position owned by PRD 3) and the
            // density ladder — positions no PRD §6 boundary row covers and whose
            // migration this leaf does not own. The promotion is filed as a
            // follow-up rather than smuggled in with the code.
            //
            // Structurally this covers both spec-backed scalar readers —
            // Contract C's `resolve_length_scalar_arg` and its ANGLE sibling
            // `resolve_angle_scalar_arg`, which since PRD 3 leaf β shares the
            // canonical `angle_spec()` and so renders a migration hint here too.
            diagnostics.push(
                Diagnostic::warning(rej.message(builtin, arg_name))
                    .with_code(reify_core::DiagnosticCode::DimensionedArgRejected),
            );
            None
        }
    }
}

/// Resolve an ANGLE-dimensioned scalar arg to its SI value (radians).
/// EVALUATES the arg expr (task ε): an inline dimensioned-angle literal, a
/// `ValueRef → ANGLE Scalar` (let-bound `let tol = 1deg`), or an angle-typed
/// arithmetic expression all WORK. A `Value::Undef` (missing cell, etc.)
/// degrades quietly; a defined-but-wrong value (wrong dimension, non-Scalar)
/// pushes exactly one `Severity::Warning` naming `builtin`/`arg_name` — and,
/// since PRD 3 leaf β, the repair instruction minted by `angle_spec()`. Pins
/// the ANGLE dimension for the angular-tolerance args of `faces_by_normal` /
/// `edges_parallel_to`.
///
/// Shares the ONE canonical `arg_acceptance::angle_spec()` with every other
/// angle-bearing position, exactly as [`resolve_length_scalar_arg`] shares
/// `length_spec()` — previously this path reached `resolve_spec_arg` through an
/// arbitrary-dimension indirection that built its own inline `ArgSpec` with
/// `migration_hint: None`, so an angle rejection told the author what was wrong
/// but never how to fix it, while the LENGTH sibling did. That indirection had
/// no other caller and died with the fix.
pub(in crate::geometry_ops) fn resolve_angle_scalar_arg(
    expr: &reify_ir::CompiledExpr,
    values: &reify_ir::ValueMap,
    builtin: &str,
    arg_name: &str,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<f64> {
    resolve_spec_arg(
        expr,
        values,
        &crate::arg_acceptance::angle_spec(),
        builtin,
        arg_name,
        diagnostics,
    )
}

/// Resolve a LENGTH-dimensioned scalar arg to its SI value (metres).
/// EVALUATES the arg expr (task ε): an inline dimensioned-length literal, a
/// `ValueRef → LENGTH Scalar` (let-bound `let z = 0mm`), or a length-typed
/// arithmetic expression all WORK. A `Value::Undef` degrades quietly; a
/// defined-but-wrong value pushes exactly one `Severity::Warning` naming
/// `builtin`/`arg_name`. Pins the LENGTH dimension for the z-plane / tolerance
/// args of `edges_at_height` and the tolerance arg of `geo_equiv`.
///
/// Shares the ONE canonical `arg_acceptance::length_spec()` with the
/// pattern/mirror chokepoint `named::eval_named_arg_length` (task 5214 amendment) —
/// previously this path built its own hint-less inline `ArgSpec`, so the two
/// helpers emitted DIFFERENT text for the identical "`Real` where a `Length`
/// was required" error, breaking this doc's own byte-uniformity claim.
pub(in crate::geometry_ops) fn resolve_length_scalar_arg(
    expr: &reify_ir::CompiledExpr,
    values: &reify_ir::ValueMap,
    builtin: &str,
    arg_name: &str,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<f64> {
    resolve_spec_arg(
        expr,
        values,
        &crate::arg_acceptance::length_spec(),
        builtin,
        arg_name,
        diagnostics,
    )
}

/// Read a `Value::Scalar` whose `dimension` is `expected_dim` and return its
/// SI value. `None` for any other shape (wrong dimension, non-Scalar).
fn scalar_si_with_dim(
    value: &reify_ir::Value,
    expected_dim: reify_core::DimensionVector,
) -> Option<f64> {
    match value {
        reify_ir::Value::Scalar {
            si_value,
            dimension,
        } if *dimension == expected_dim => Some(*si_value),
        _ => None,
    }
}

/// Human-readable expected-type label for a `Range<dim>` rejection diagnostic
/// (task ε). The two real callers pin `LENGTH` (`edges_by_length`) and `AREA`
/// (`faces_by_area`); any other dimension degrades to a bare `"Range"`.
fn range_expected_label(expected_dim: reify_core::DimensionVector) -> &'static str {
    if expected_dim == reify_core::DimensionVector::LENGTH {
        "Range<Length>"
    } else if expected_dim == reify_core::DimensionVector::AREA {
        "Range<Area>"
    } else {
        "Range"
    }
}

/// Short label for a `Value` that failed `Range<dim>` classification, used as
/// the `got` field of the rejection diagnostic (task ε). A `Value::Range` is
/// distinguished as half-open (one bound `None`) vs. carrying a wrong-dimension
/// / non-Scalar bound, so the Warning names what actually went wrong; any other
/// value is labelled by its kind.
fn range_got_label(value: &reify_ir::Value) -> String {
    match value {
        reify_ir::Value::Range { lower, upper, .. } if lower.is_none() || upper.is_none() => {
            "half-open Range".to_string()
        }
        reify_ir::Value::Range { .. } => {
            "Range with a wrong-dimension or non-Scalar bound".to_string()
        }
        reify_ir::Value::Real(_) => "Real".to_string(),
        reify_ir::Value::Scalar { dimension, .. } => dimension.diagnostic_scalar_label(),
        reify_ir::Value::Bool(_) => "Bool".to_string(),
        reify_ir::Value::Int(_) => "Int".to_string(),
        reify_ir::Value::Point(_) => "Point".to_string(),
        reify_ir::Value::Vector(_) => "Vector".to_string(),
        _ => "non-Range value".to_string(),
    }
}

/// Resolve a `Range<Quantity>` arg to its `(lower_si, upper_si)` SI bounds,
/// both dimensioned `expected_dim`, emitting a `Severity::Warning` when the
/// caller passes a defined-but-wrong value.
///
/// Evaluate-then-accept (task ε): the arg expr is EVALUATED against `values`
/// (via [`eval_arg_value`]) and the resulting `Value` classified. `eval_expr`
/// lowers an inline `RangeConstructor` — including one with computed bounds
/// such as `0mm..(20mm + 30mm)` — to a `Value::Range`, and a `ValueRef →
/// Value::Range` (the common let-bound `let r = 0mm..50mm` form) reads the
/// cell; so the former Literal/ValueRef/RangeConstructor shape-match COLLAPSES
/// into one `Value::Range` classification, and the γ "inline computed bound →
/// silent fall-through" behaviour is gone. Both bounds must be present (a
/// half-open range is rejected — the v0.1 filtered selectors require a closed
/// `[lo, hi]` window) and dimensioned `expected_dim`.
///
/// | evaluated arg value                                 | return       | diagnostic?     |
/// |-----------------------------------------------------|--------------|-----------------|
/// | `Value::Undef` (missing/Undef cell, user-fn arg)    | `None`       | no — quiet      |
/// | closed `Value::Range` of two `expected_dim` Scalars | `Some((..))` | no              |
/// | non-Range, half-open, or wrong-dimension bound      | `None`       | yes — 1 Warning |
pub(in crate::geometry_ops) fn resolve_range_dim_arg(
    expr: &reify_ir::CompiledExpr,
    values: &reify_ir::ValueMap,
    expected_dim: reify_core::DimensionVector,
    builtin: &str,
    arg_name: &str,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<(f64, f64)> {
    use crate::arg_acceptance::ArgRejection;

    let value = eval_arg_value(expr, values);

    // Quiet degradation: an Undef value (missing cell, or a user-fn/meta arg the
    // local ctx can't evaluate) returns None with no diagnostic.
    if matches!(value, reify_ir::Value::Undef) {
        return None;
    }

    // A closed Range of two `expected_dim` Scalars resolves to its SI bounds.
    if let reify_ir::Value::Range {
        lower: Some(lo),
        upper: Some(hi),
        ..
    } = &value
        && let (Some(lo_si), Some(hi_si)) = (
            scalar_si_with_dim(lo, expected_dim),
            scalar_si_with_dim(hi, expected_dim),
        )
    {
        return Some((lo_si, hi_si));
    }

    // Defined-but-wrong (non-Range, half-open, or wrong-dimension bound): emit
    // exactly one Warning naming builtin/arg/Range<dim>/got (byte-uniform
    // wording with the density / vec3 / scalar-bound paths).
    diagnostics.push(Diagnostic::warning(
        ArgRejection {
            got: range_got_label(&value),
            expected: range_expected_label(expected_dim),
            migration_hint: None,
        }
        .message(builtin, arg_name),
    ));
    None
}

/// Scan `values` for the `Value::GeometryHandle` whose `kernel_handle ==
/// parent_body_kh` and return its `(realization_ref, upstream_values_hash)`.
///
/// Used by `dispatch_shared_edges` to recover the parent solid's hash for edge
/// sub-handle construction (PRD §4 cache coherence): edge sub-handles must
/// compose from the parent solid's `upstream_values_hash`, not from a face
/// sub-handle's hash. The parent solid cell is hydrated into `values` by
/// `Engine::post_process_geometry_handle_cells` in engine_build.rs.
///
/// Returns `None` when no matching cell is found (e.g. unnamed inline solid),
/// causing the caller to fall through per PRD invariant #2 (never
/// partial-construct sub-handles from a non-hydrated geometry cell).
///
/// # Uniqueness assumption
/// Kernel handles are unique per shape within a session (PRD §4 intra-session
/// handle persistence), so at most one `Value::GeometryHandle` in `values`
/// carries any given `kernel_handle`. The linear scan returns on the first
/// match; that match is expected to be the only one.
pub(in crate::geometry_ops) fn resolve_owner_solid_handle(
    values: &reify_ir::ValueMap,
    parent_body_kh: GeometryHandleId,
) -> Option<(reify_core::identity::RealizationNodeId, [u8; 32])> {
    for (_, value) in values.iter() {
        if let reify_ir::Value::GeometryHandle {
            realization_ref,
            upstream_values_hash,
            kernel_handle,
        } = value
            && *kernel_handle == Some(parent_body_kh)
        {
            return Some((realization_ref.clone(), *upstream_values_hash));
        }
    }
    None
}

/// Resolve a geometry-handle arg to a `GeometryHandleId` via `named_steps`.
///
/// Matches three structural shapes — never evaluating the arg (the ordering
/// invariant esc-4358-124: a geometry-query leaf must reduce to a `Literal`
/// structurally, before any `eval_expr` pass):
///
/// * `CompiledExprKind::ValueRef(id)` / `CrossSubGeometryRef(id)` — the
///   established OR-pattern convention (reify-ir/src/expr.rs). The `self.<sub>`
///   cross-sub `proc.build_volume` arg resolves whether it lowered to a
///   forward-declared scoped `ValueRef` or a genuine-realization
///   `CrossSubGeometryRef`. A cross-sub handle carries a scoped
///   `<parent>.<sub>` entity stamp, and `seed_cross_sub_named_steps` keys it in
///   `named_steps` by the composed `"<sub>.<member>"` key (engine_build.rs), so
///   a dotted entity looks up that composed key; a plain same-template ref
///   (dot-free entity) keeps the bare-member lookup.
/// * `CompiledExprKind::IndexAccess { object: ValueRef(proc), index:
///   Literal("build_volume") }` — the cross-`let` structure-instance member
///   access shape: `let proc = FdmPrinter()` is a `StructureRef`-typed value
///   cell (NOT a `sub`) whose `.member` projection lowers to `IndexAccess` via
///   SIR-α field projection (reify-compiler/src/expr.rs). Compose the same
///   `"<binding>.<member>"` key that the cross-`let` seeding in
///   `check_constraints_post_geometry` stamps — `<binding>` is the object
///   ValueRef's bare member (the `proc` binding name), `<member>` is the
///   string-literal index (task 4358 ε step-10).
///
/// Returns `None` for any other expr shape or a missing `named_steps` entry —
/// caller maps to the "unsupported arg shape → fall through" behaviour.
pub(in crate::geometry_ops) fn resolve_geometry_handle_arg(
    expr: &reify_ir::CompiledExpr,
    named_steps: &HashMap<String, KernelHandle>,
) -> Option<GeometryHandleId> {
    let key = match &expr.kind {
        reify_ir::CompiledExprKind::ValueRef(id)
        | reify_ir::CompiledExprKind::CrossSubGeometryRef(id) => {
            // `rsplit_once('.')` is exactly "if entity contains '.', take the
            // last segment as the sub name": `Some((_, sub))` ⟺ dotted entity,
            // `sub` = everything after the final '.'
            // (== `entity.rsplit('.').next().unwrap()`).
            match id.entity.rsplit_once('.') {
                Some((_, sub)) => format!("{}.{}", sub, id.member),
                None => id.member.clone(),
            }
        }
        reify_ir::CompiledExprKind::IndexAccess { object, index } => {
            let (reify_ir::CompiledExprKind::ValueRef(obj_id)
            | reify_ir::CompiledExprKind::CrossSubGeometryRef(obj_id)) = &object.kind
            else {
                return None;
            };
            let reify_ir::CompiledExprKind::Literal(reify_ir::Value::String(member)) = &index.kind
            else {
                return None;
            };
            format!("{}.{}", obj_id.member, member)
        }
        _ => return None,
    };
    named_steps.get(&key).map(|kh| kh.id)
}

/// Resolve a `CompiledExprKind::ValueRef` arg to the full parent
/// `Value::GeometryHandle` fields: `(realization_ref, upstream_values_hash,
/// kernel_handle)`. Returns `None` for any non-`ValueRef` shape, a missing
/// cell, or a cell that is not a `Value::GeometryHandle` — the caller falls
/// through, leaving the selector cell at its compiled default (`Value::Undef`).
///
/// PRD §4 invariant #2: sub-handles must never be partially constructed from
/// a non-hydrated geometry cell. This gate enforces that contract at the
/// dispatch boundary.
pub(in crate::geometry_ops) fn resolve_parent_geometry_handle_arg(
    expr: &reify_ir::CompiledExpr,
    values: &reify_ir::ValueMap,
) -> Option<(
    reify_core::identity::RealizationNodeId,
    [u8; 32],
    GeometryHandleId,
)> {
    let cell_id = match &expr.kind {
        reify_ir::CompiledExprKind::ValueRef(id) => id,
        _ => return None,
    };
    match values.get(cell_id)? {
        reify_ir::Value::GeometryHandle {
            realization_ref,
            upstream_values_hash,
            kernel_handle,
        } => kernel_handle.map(|kh| (realization_ref.clone(), *upstream_values_hash, kh)),
        _ => None,
    }
}

/// Resolve a selector name/label string arg (the `face`/`edge`/`solid_body`
/// builtin name and the ad-hoc `@face`/`@edge` base/label) to an OWNED
/// `String`, emitting a `Severity::Warning` when the caller passes a
/// defined-but-wrong value.
///
/// Evaluate-then-accept (task ε): the arg expr is EVALUATED against `values`
/// (via [`eval_arg_value`]) and the resulting `Value` classified. A `ValueRef →
/// Value::String` cell now resolves (the named-leaf `face(body, label_var)`
/// form), while an inline `Literal(Value::String)` evaluates to itself —
/// functionally identical to the prior `Literal`-match. The return type changed
/// from `Option<&str>` to `Option<String>` because the evaluated `Value` is
/// owned by the local eval, not borrowed from `expr`.
///
/// | evaluated arg value                              | return    | diagnostic?     |
/// |--------------------------------------------------|-----------|-----------------|
/// | `Value::Undef` (missing/Undef cell, user-fn arg) | `None`    | no — quiet      |
/// | `Value::String(s)`                               | `Some(s)` | no              |
/// | any other defined value (Int, Real, …)           | `None`    | yes — 1 Warning |
///
/// NOTE (ad-hoc context): `try_eval_ad_hoc_selector` carries no `ValueMap` in
/// its signature — it is a public API whose callers (`post_process_ad_hoc_selectors`
/// in `engine_build.rs` and the `ad_hoc_selector_smoke_tests`) are outside task
/// ε's module scope — so it evaluates base/label against a LOCAL empty
/// `ValueMap`. Ad-hoc base/label compile to string literals in practice (see
/// `reify_compiler` `expr.rs` `AdHocSelector`), which evaluate identically
/// against any context; a stray `ValueRef` there degrades to quiet `Undef`
/// exactly as before (no regression). The named-leaf caller
/// (`eval_named_leaf_selector_ctor`) threads the real `values`, so
/// `face(body, label_var)` resolves a `ValueRef → String` cell.
pub(in crate::geometry_ops) fn resolve_string_literal_arg(
    expr: &reify_ir::CompiledExpr,
    values: &reify_ir::ValueMap,
    builtin: &str,
    arg_name: &str,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<String> {
    use crate::arg_acceptance::ArgRejection;

    let value = eval_arg_value(expr, values);

    match value {
        // Quiet degradation: an Undef value (missing cell, or a user-fn/meta arg
        // the local ctx can't evaluate) returns None with no diagnostic —
        // behaviourally identical to the prior non-`Literal(String)` fall-through.
        reify_ir::Value::Undef => None,
        reify_ir::Value::String(s) => Some(s),
        // Defined-but-wrong (non-String): emit exactly one Warning naming
        // builtin/arg/String/got (byte-uniform wording with the density / point /
        // vec3 / range / int paths).
        other => {
            diagnostics.push(Diagnostic::warning(
                ArgRejection {
                    got: string_got_label(&other),
                    expected: "String",
                    migration_hint: None,
                }
                .message(builtin, arg_name),
            ));
            None
        }
    }
}

/// Resolve a `faces_by_surface_kind` kind arg: a String literal naming a
/// canonical [`reify_ir::FaceSurfaceKind`] ("Plane"/"Cylinder"/…). Returns
/// `None` (with one Warning) for a non-String value or an unrecognised name,
/// leaving the cell at `Value::Undef`. (task 3523)
pub(in crate::geometry_ops) fn resolve_face_surface_kind_arg(
    expr: &reify_ir::CompiledExpr,
    values: &reify_ir::ValueMap,
    builtin: &str,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<reify_ir::FaceSurfaceKind> {
    let name = resolve_string_literal_arg(expr, values, builtin, "kind", diagnostics)?;
    match reify_ir::FaceSurfaceKind::try_from_str(&name) {
        Ok(k) => Some(k),
        Err(_) => {
            diagnostics.push(Diagnostic::warning(format!(
                "{builtin}: unrecognised surface kind \"{name}\" (expected one of \
                 Plane/Cylinder/Cone/Sphere/Torus/BezierSurface/BSplineSurface/\
                 OffsetSurface/Other); cell left at Undef"
            )));
            None
        }
    }
}

/// Resolve an `edges_by_curve_kind` kind arg: a String literal naming a
/// canonical [`reify_ir::EdgeCurveKind`] ("Line"/"Circle"/…). Returns `None`
/// (with one Warning) for a non-String value or an unrecognised name. (task 3523)
pub(in crate::geometry_ops) fn resolve_edge_curve_kind_arg(
    expr: &reify_ir::CompiledExpr,
    values: &reify_ir::ValueMap,
    builtin: &str,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<reify_ir::EdgeCurveKind> {
    let name = resolve_string_literal_arg(expr, values, builtin, "kind", diagnostics)?;
    match reify_ir::EdgeCurveKind::try_from_str(&name) {
        Ok(k) => Some(k),
        Err(_) => {
            diagnostics.push(Diagnostic::warning(format!(
                "{builtin}: unrecognised curve kind \"{name}\" (expected one of \
                 Line/Circle/Ellipse/Hyperbola/Parabola/BezierCurve/BSplineCurve/\
                 OffsetCurve/Other); cell left at Undef"
            )));
            None
        }
    }
}

/// Resolve an extremal-selector `axis` arg: a String literal "X"/"Y"/"Z" mapped
/// to the axis index 0/1/2 (matching `LeafQuery::ByExtremal*.axis_index`, which
/// `resolve_leaf` maps back to `selector_vocabulary_v2::Axis`). Case-sensitive
/// canonical names, mirroring `FaceSurfaceKind::try_from_str`. (task 3523)
pub(in crate::geometry_ops) fn resolve_axis_index_arg(
    expr: &reify_ir::CompiledExpr,
    values: &reify_ir::ValueMap,
    builtin: &str,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<u8> {
    let name = resolve_string_literal_arg(expr, values, builtin, "axis", diagnostics)?;
    match name.as_str() {
        "X" => Some(0),
        "Y" => Some(1),
        "Z" => Some(2),
        _ => {
            diagnostics.push(Diagnostic::warning(format!(
                "{builtin}: unrecognised axis \"{name}\" (expected \"X\", \"Y\", or \
                 \"Z\"); cell left at Undef"
            )));
            None
        }
    }
}

/// Resolve an extremal-selector `sense` arg: a String literal "Max"/"Min" mapped
/// to `max: bool` (true = Max). Case-sensitive. (task 3523)
pub(in crate::geometry_ops) fn resolve_extremal_sense_arg(
    expr: &reify_ir::CompiledExpr,
    values: &reify_ir::ValueMap,
    builtin: &str,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<bool> {
    let name = resolve_string_literal_arg(expr, values, builtin, "sense", diagnostics)?;
    match name.as_str() {
        "Max" => Some(true),
        "Min" => Some(false),
        _ => {
            diagnostics.push(Diagnostic::warning(format!(
                "{builtin}: unrecognised sense \"{name}\" (expected \"Max\" or \
                 \"Min\"); cell left at Undef"
            )));
            None
        }
    }
}

/// Short human-readable label for a `Value` that failed String classification,
/// used as the `got` field of the rejection diagnostic (task ε).
fn string_got_label(value: &reify_ir::Value) -> String {
    match value {
        reify_ir::Value::Int(_) => "Int".to_string(),
        reify_ir::Value::Real(_) => "Real".to_string(),
        reify_ir::Value::Scalar { dimension, .. } => dimension.diagnostic_scalar_label(),
        reify_ir::Value::Bool(_) => "Bool".to_string(),
        reify_ir::Value::Vector(_) => "Vector".to_string(),
        reify_ir::Value::Point(_) => "Point".to_string(),
        _ => "non-String value".to_string(),
    }
}

#[cfg(test)]
mod tests;
