//! The `Type::Error` anti-cascade sentinel: the poison policy and its
//! producer/consumer helpers.
//!
//! # Poison policy (task-448 / task-1912 / task-1921 / task-1969)
//!
//! `Type::Error` is the poison-value sentinel for type-inference failure. Any
//! producer site that emits a `Severity::Error` diagnostic for a truly
//! unrecoverable type-inference failure must pair it with a `Type::Error`
//! result so consumer guards (`type_compat::implicitly_converts_to`,
//! `type_compat::type_compatible`, `operator_typing::infer_binop_type`) can
//! short-circuit and suppress cascading diagnostics.
//!
//! ## Canonical producer helpers
//!
//! `make_poison_literal(diagnostics, diagnostic)` constructs the diagnostic,
//! pushes it into the queue, and returns
//! `CompiledExpr::literal(Value::Undef, Type::Error)`.  The "push paired with
//! poison" invariant is enforced **by construction**: the caller passes the
//! `Diagnostic` value directly so there is no separate push step to accidentally
//! omit.  A `debug_assert!` on the diagnostic's severity catches callers that
//! mistakenly pass a `Warning` or `Info` value.
//!
//! `make_poison_type(diagnostics, diagnostic)` is the parallel helper for
//! ICE-path producer sites that assign a `Type` to a local variable rather than
//! returning a `CompiledExpr`.  It carries the same by-construction invariant.
//! `grep "make_poison_"` finds every producer site uniformly.
//!
//! ## Consumer propagation helper
//!
//! `propagate_poison()` returns `CompiledExpr::literal(Value::Undef, Type::Error)`
//! without any `debug_assert!`.  It is for consumer sites that propagate an
//! already-existing `Type::Error` without emitting a new diagnostic, making
//! producer vs. consumer sites grep-distinct.
//!
//! ## Intentional non-Error fallbacks
//!
//! Some producers emit a diagnostic but return a non-`Type::Error` fallback
//! because the fallback type is semantically correct for downstream checks
//! (e.g. `Type::Bool` for determinacy predicates, `Type::String` for meta-block
//! access, `Type::Enum(name)` for unknown enum variants).  For the authoritative
//! enumeration and rationale see
//! `crates/reify-compiler/tests/harness_type_checking/expr_error_sentinel_tests.rs` (task-1921).
//!
//! All other `Value::Undef`-returning error branches route through
//! `make_poison_literal` per the audit in task-1921.

use reify_core::{Diagnostic, DiagnosticCode, DiagnosticLabel, Severity, Type};
use reify_ir::{CompiledExpr, Value};

use crate::direction_operators;

/// Return a `CompiledExpr` poison literal (`Value::Undef, Type::Error`) for
/// use at any producer site that emits a `Severity::Error` diagnostic.
///
/// # Anti-cascade contract (task-448 / task-1912 / task-1921)
///
/// `Type::Error` is the poison-value sentinel: once a sub-expression is typed
/// as `Type::Error`, consumer guards in `type_compat.rs`
/// (`implicitly_converts_to`, `type_compatible`), in `operator_typing.rs`
/// (`infer_binop_type`), in `member_access.rs` (aggregation) and in
/// `expr.rs` (index-access, quantifier) short-circuit and avoid
/// emitting cascading type-mismatch diagnostics on top of the root-cause error.
///
/// # By-construction invariant (task-1969)
///
/// The caller passes a pre-constructed `Diagnostic` directly; this helper
/// pushes it into the queue and then returns the poison literal.  The
/// "push paired with poison" invariant is therefore enforced **by construction**
/// rather than by a post-hoc `debug_assert!` over queue indices.
///
/// A `debug_assert!` on the diagnostic's severity catches callers that
/// mistakenly pass a `Warning` or `Info` diagnostic.  `#[track_caller]`
/// ensures a failing assert points to the producer site, not this body.
///
/// All producer sites that return `Type::Error` **and** emit their own
/// diagnostic should route through this helper.  Consumer sites that propagate
/// an existing `Type::Error` without emitting a new diagnostic should use
/// [`propagate_poison`] instead.  ICE-path producer sites that assign a `Type`
/// to a local variable route through the parallel [`make_poison_type`] helper.
#[track_caller]
pub(crate) fn make_poison_literal(
    diagnostics: &mut Vec<Diagnostic>,
    diagnostic: Diagnostic,
) -> CompiledExpr {
    debug_assert!(
        diagnostic.severity == Severity::Error,
        "make_poison_literal requires a Severity::Error diagnostic; \
         got severity={:?} — did you pass a Warning or Info by mistake?",
        diagnostic.severity,
    );
    diagnostics.push(diagnostic);
    CompiledExpr::literal(Value::Undef, Type::Error)
}

/// Build the missing-key poison for a keyed-sub access whose string-literal key
/// is not in the sub's author-assigned key set (`vents["ghost"]`, ghost ∉ keys;
/// task 3931 γ, spec §3.4).
///
/// Shared by BOTH keyed branches — the member-access form
/// (`keyed_sub["key"].member`) and the bare-access form (`keyed_sub["key"]`) —
/// so the message and label text live in ONE place and cannot drift between the
/// two copies (amend, suggestion 3). Emits the named diagnostic and returns an
/// `Undef` literal typed `result_type` (the accessed member's static type for
/// the member form, the element `StructureRef` for the bare form, or
/// `Type::Error` when unknown): a clean eval-graph failure, never a panic.
pub(crate) fn keyed_missing_key_poison(
    diagnostics: &mut Vec<Diagnostic>,
    sub_name: &str,
    key: &str,
    span: reify_core::SourceSpan,
    result_type: Type,
) -> CompiledExpr {
    diagnostics.push(
        Diagnostic::error(format!("no keyed member '{key}' in keyed sub '{sub_name}'"))
            .with_label(DiagnosticLabel::new(span, "no such key")),
    );
    CompiledExpr::literal(Value::Undef, result_type)
}

/// Build the computed-index poison for a keyed-sub access whose index is not a
/// string literal (`vents[which]`; computed keyed indices are deferred to a
/// follow-up, PRD §6).
///
/// Shared by both keyed branches (member-access and bare-access) so the
/// "unsupported in v1" message and label text live in ONE place (amend,
/// suggestion 3). Emits the named diagnostic and returns an `Undef` literal
/// typed `result_type`.
pub(crate) fn keyed_computed_index_poison(
    diagnostics: &mut Vec<Diagnostic>,
    sub_name: &str,
    span: reify_core::SourceSpan,
    result_type: Type,
) -> CompiledExpr {
    diagnostics.push(
        Diagnostic::error(format!(
            "computed keyed index on '{sub_name}' is not supported in v1; use a string-literal key"
        ))
        .with_label(DiagnosticLabel::new(span, "computed key unsupported")),
    );
    CompiledExpr::literal(Value::Undef, result_type)
}

/// Return a `Type::Error` poison sentinel for ICE-path producer sites that
/// assign a `Type` to a local variable rather than returning a `CompiledExpr`.
///
/// Mirrors [`make_poison_literal`] for the Type-level ICE-path fallbacks
/// (range-no-bounds, match-no-arms, unresolved-sub-member-type, non-collection
/// iteration, non-collection index) so that all producer sites route through a
/// helper and `grep "make_poison_"` finds every producer site uniformly.
///
/// Applies the same by-construction invariant as [`make_poison_literal`]: the
/// caller passes the `Diagnostic` directly; this helper pushes it and returns
/// `Type::Error`.  `debug_assert!` checks severity; `#[track_caller]` ensures
/// a failing assert blames the producer site.
#[track_caller]
pub(crate) fn make_poison_type(diagnostics: &mut Vec<Diagnostic>, diagnostic: Diagnostic) -> Type {
    debug_assert!(
        diagnostic.severity == Severity::Error,
        "make_poison_type requires a Severity::Error diagnostic; \
         got severity={:?} — did you pass a Warning or Info by mistake?",
        diagnostic.severity,
    );
    diagnostics.push(diagnostic);
    Type::Error
}

/// Emit the canonical `ArithOperandKind` diagnostic — "operator `{op}` is
/// undefined for operand kinds `{left}` and `{right}`", plus "; write
/// vector(d)" when either operand is a `Direction`
/// ([`direction_operators::arith_operand_hint`]), labeled "unsupported operand
/// kinds" — via [`make_poison_type`], poisoning to `Type::Error`.
///
/// Shared by the Add/Sub dimensioned-Complex guard and the Mul/Div guard
/// (task compiler-type-hygiene β2/5163) so the message/label form has one
/// source of truth instead of diverging by copy as more binop operand-kind
/// guards accrete.
pub(crate) fn poison_arith_operand_kind(
    diagnostics: &mut Vec<Diagnostic>,
    op: &str,
    left_ty: &Type,
    right_ty: &Type,
    span: reify_core::SourceSpan,
) -> Type {
    let hint = direction_operators::arith_operand_hint(left_ty, right_ty)
        .map_or(String::new(), |hint| format!("; {hint}"));
    let (left, right) = Type::pair_names(left_ty, right_ty);
    make_poison_type(
        diagnostics,
        Diagnostic::error(format!(
            "operator `{op}` is undefined for operand kinds `{left}` and `{right}`{hint}",
        ))
        .with_code(DiagnosticCode::ArithOperandKind)
        .with_label(DiagnosticLabel::new(span, "unsupported operand kinds")),
    )
}

/// Emit the `ArithOperandKind` diagnostic for a matrix product whose inner extents
/// disagree, via [`make_poison_type`], poisoning to `Type::Error`. It states both
/// counts because the operand kinds are fine and `Tensor2x3`, a rank and an N, does
/// not read as rows and columns.
pub(crate) fn poison_matrix_product_shape(
    diagnostics: &mut Vec<Diagnostic>,
    (left_ty, left_cols): (&Type, usize),
    (right_ty, right_rows): (&Type, usize),
    span: reify_core::SourceSpan,
) -> Type {
    let (left, right) = Type::pair_names(left_ty, right_ty);
    make_poison_type(
        diagnostics,
        Diagnostic::error(format!(
            "matrix product `{left}` * `{right}`: the left operand has {left_cols} columns \
             but the right operand has {right_rows} rows",
        ))
        .with_code(DiagnosticCode::ArithOperandKind)
        .with_label(DiagnosticLabel::new(span, "inner dimensions differ")),
    )
}

/// Emit the `DimensionExponentOverflow` diagnostic for a `*`/`/` whose
/// combined dimension has an exponent that does not fit `Rational`, labeled on
/// the operator node, via [`make_poison_type`], poisoning to `Type::Error`.
pub(crate) fn poison_dimension_overflow(
    diagnostics: &mut Vec<Diagnostic>,
    op: &str,
    left_ty: &Type,
    right_ty: &Type,
    span: reify_core::SourceSpan,
) -> Type {
    make_poison_type(
        diagnostics,
        Diagnostic::error(format!(
            "the combined dimension of `{left_ty}` {op} `{right_ty}` has an exponent out of range",
        ))
        .with_code(DiagnosticCode::DimensionExponentOverflow)
        .with_label(DiagnosticLabel::new(
            span,
            "combined dimension out of range",
        )),
    )
}

/// Emit the `DimParamCompound` diagnostic for a `*` or `/` in a
/// dimension-generic fn body whose result needs a compound dimension of a
/// dimension parameter (Q², Q·Length, Q⁻¹, Q·P, Q/P), labeled on the operator
/// node, via [`make_poison_type`], poisoning to `Type::Error`.
pub(crate) fn poison_dim_param_compound(
    diagnostics: &mut Vec<Diagnostic>,
    op: &str,
    left_ty: &Type,
    right_ty: &Type,
    span: reify_core::SourceSpan,
) -> Type {
    dim_param_compound_poison(
        diagnostics,
        format!(
            "`{left_ty}` {op} `{right_ty}` needs a compound dimension of a dimension \
             parameter, which is not supported",
        ),
        span,
    )
}

/// Emit the `DimParamCompound` diagnostic for `base ^ exponent` with a
/// `Scalar<Q>` base, naming the exponent that broke the rule and the rule
/// itself: only the integer literals 0 and 1 are typeable
/// (`operator_typing::scalar_param_pow_result`). `exponent` is
/// `operator_typing::integer_literal_exponent` of the exponent node; for
/// `None` (not an integer literal) the message names `exponent_ty` instead.
pub(crate) fn poison_dim_param_compound_pow(
    diagnostics: &mut Vec<Diagnostic>,
    base_ty: &Type,
    exponent: Option<i32>,
    exponent_ty: &Type,
    span: reify_core::SourceSpan,
) -> Type {
    let exponent = match exponent {
        Some(n) => format!("`{n}`"),
        None => format!("`{exponent_ty}` (not an integer literal)"),
    };
    dim_param_compound_poison(
        diagnostics,
        format!(
            "`{base_ty}` ^ {exponent} needs a compound dimension of a dimension parameter, \
             which is not supported: only `^ 0` and `^ 1` are typeable on a `{base_ty}` base",
        ),
        span,
    )
}

/// The one `DimParamCompound` construction site behind
/// [`poison_dim_param_compound`] and [`poison_dim_param_compound_pow`].
fn dim_param_compound_poison(
    diagnostics: &mut Vec<Diagnostic>,
    message: String,
    span: reify_core::SourceSpan,
) -> Type {
    make_poison_type(
        diagnostics,
        Diagnostic::error(message)
            .with_code(DiagnosticCode::DimParamCompound)
            .with_label(DiagnosticLabel::new(
                span,
                "compound dimension on a dimension parameter",
            )),
    )
}

/// Emit the `DimensionExponentOverflow` diagnostic for a math builtin call
/// whose result dimension has an exponent that does not fit `Rational`,
/// naming the builtin and its argument types, labeled on the call node, via
/// [`make_poison_type`], poisoning to `Type::Error`.
pub(crate) fn poison_builtin_dimension_overflow(
    diagnostics: &mut Vec<Diagnostic>,
    name: &str,
    args: &[CompiledExpr],
    span: reify_core::SourceSpan,
) -> Type {
    let arg_types = args
        .iter()
        .map(|arg| arg.result_type.to_string())
        .collect::<Vec<_>>()
        .join(", ");
    make_poison_type(
        diagnostics,
        Diagnostic::error(format!(
            "the result dimension of `{name}({arg_types})` has an exponent out of range"
        ))
        .with_code(DiagnosticCode::DimensionExponentOverflow)
        .with_label(DiagnosticLabel::new(span, "result dimension out of range")),
    )
}

/// Return a `CompiledExpr` poison literal for **consumer-propagation** sites.
///
/// Unlike [`make_poison_literal`], this helper takes no diagnostic argument and
/// performs no `debug_assert!`.  It is for consumer sites that propagate an
/// existing `Type::Error` without emitting a new diagnostic — for example, the
/// already-poisoned short-circuit at the non-aggregation member-access arm.
///
/// Using this helper (rather than the raw `CompiledExpr::literal(Value::Undef,
/// Type::Error)`) makes producer vs. consumer sites grep-distinct.
pub(crate) fn propagate_poison() -> CompiledExpr {
    CompiledExpr::literal(Value::Undef, Type::Error)
}

#[cfg(test)]
mod tests;

/// Pins for the two `DimParamCompound` producers (task #7837).
#[cfg(test)]
mod dim_param_compound_tests {
    use super::*;

    use reify_core::SourceSpan;

    fn q() -> Type {
        Type::ScalarParam("Q".to_string())
    }

    /// Asserts `diagnostics` holds exactly one `DimParamCompound` error,
    /// labeled once on `span`, and returns its message.
    fn single_compound_error(diagnostics: &[Diagnostic], span: SourceSpan) -> &str {
        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        let d = &diagnostics[0];
        assert_eq!(d.severity, Severity::Error);
        assert_eq!(d.code, Some(DiagnosticCode::DimParamCompound));
        assert_eq!(d.labels.len(), 1, "{:?}", d.labels);
        assert_eq!(d.labels[0].span, span);
        &d.message
    }

    #[test]
    fn mul_div_form_pushes_one_error_naming_both_operands_and_poisons() {
        let mut diagnostics = vec![];
        let span = SourceSpan::new(3, 8);
        let ty = poison_dim_param_compound(&mut diagnostics, "*", &q(), &q(), span);
        assert_eq!(ty, Type::Error);
        let message = single_compound_error(&diagnostics, span);
        assert!(message.contains("`Scalar<Q>` * `Scalar<Q>`"), "{message}");
    }

    /// The `^` form names the literal exponent that broke the rule, and the
    /// rule itself.
    #[test]
    fn pow_form_names_the_integer_exponent_and_the_allowed_set() {
        let mut diagnostics = vec![];
        let span = SourceSpan::new(0, 5);
        let ty = poison_dim_param_compound_pow(&mut diagnostics, &q(), Some(2), &Type::Int, span);
        assert_eq!(ty, Type::Error);
        let message = single_compound_error(&diagnostics, span);
        assert!(message.contains("`Scalar<Q>` ^ `2`"), "{message}");
        assert!(message.contains("only `^ 0` and `^ 1`"), "{message}");
    }

    /// An exponent that is not an integer literal is named by its type.
    #[test]
    fn pow_form_names_a_non_literal_exponent_by_its_type() {
        let mut diagnostics = vec![];
        let span = SourceSpan::new(0, 5);
        poison_dim_param_compound_pow(&mut diagnostics, &q(), None, &Type::Int, span);
        let message = single_compound_error(&diagnostics, span);
        assert!(
            message.contains("`Scalar<Q>` ^ `Int` (not an integer literal)"),
            "{message}"
        );
        assert!(message.contains("only `^ 0` and `^ 1`"), "{message}");
    }
}
