//! Static typing rules for the expression operators (binary, unary, comparison).

use reify_core::{Diagnostic, DiagnosticCode, DiagnosticLabel, DimensionVector, SourceSpan, Type};
use reify_ir::{BinOp, UnOp};

use crate::rank2_shape::{Rank2Shape, rank2_type};

// --- Dimension-mismatch diagnostic helpers ---

/// Build the canonical dimension-mismatch error diagnostic.
///
/// Produces `"dimension mismatch in {op_name}: {left_ty} vs {right_ty}"` with
/// `DiagnosticCode::DimensionMismatch` and the primary `"incompatible dimensions"` label.
///
/// When BOTH operands are `Type::Scalar` with a canonical name (see
/// `DimensionVector::canonical_name`) and the two names differ, attaches a
/// secondary label of the form `"<LName> and <RName> are different dimensions
/// and cannot be combined directly"` so the user sees the human-readable
/// dimension name rather than just the unit-symbol form.
pub(crate) fn format_dimension_mismatch_diagnostic(
    op_name: &str,
    left_ty: &Type,
    right_ty: &Type,
    span: SourceSpan,
) -> Diagnostic {
    // Compute the optional secondary label before building the diagnostic so
    // there is a single exit point and no early return.
    let secondary: Option<DiagnosticLabel> =
        if let (Type::Scalar { dimension: ldim }, Type::Scalar { dimension: rdim }) =
            (left_ty, right_ty)
            && let (Some(lname), Some(rname)) = (ldim.canonical_name(), rdim.canonical_name())
            && lname != rname
        {
            Some(DiagnosticLabel::new(
                span,
                format!(
                    "{lname} and {rname} are different dimensions and cannot be combined directly"
                ),
            ))
        } else {
            None
        };

    let mut d = Diagnostic::error(format!(
        "dimension mismatch in {op_name}: {left_ty} vs {right_ty}"
    ))
    .with_code(DiagnosticCode::DimensionMismatch)
    .with_label(DiagnosticLabel::new(span, "incompatible dimensions"));

    if let Some(label) = secondary {
        d = d.with_label(label);
    }

    d
}

// --- Chained comparison helpers ---

/// Returns true if `op` is a comparison operator that participates in chaining.
pub(crate) fn is_comparison_op(op: &str) -> bool {
    matches!(op, "<" | "<=" | ">" | ">=" | "==" | "!=")
}

/// Flatten a left-nested comparison chain into (operands, operators).
///
/// Given `BinOp(op2, BinOp(op1, a, b), c)` where both op1 and op2 are comparison
/// operators, returns `([a, b, c], [op1, op2])`.
///
/// `outer_op`, `left`, and `right` are the components of the outermost BinOp.
/// Precondition: `outer_op` is a comparison op and `left` is a comparison BinOp.
pub(crate) fn flatten_comparison_chain<'a>(
    outer_op: &'a str,
    left: &'a reify_ast::Expr,
    right: &'a reify_ast::Expr,
) -> (Vec<&'a reify_ast::Expr>, Vec<&'a str>) {
    match &left.kind {
        reify_ast::ExprKind::BinOp {
            op: inner_op,
            left: ll,
            right: lr,
        } if is_comparison_op(inner_op) => {
            // Recurse: flatten the left subtree first, then append current right and op
            let (mut operands, mut ops) = flatten_comparison_chain(inner_op, ll, lr);
            operands.push(right);
            ops.push(outer_op);
            (operands, ops)
        }
        _ => {
            // Base case: left is not a comparison chain; operands = [left, right], ops = [outer_op]
            (vec![left, right], vec![outer_op])
        }
    }
}

// --- BinOp resolution ---

/// Parse a string operator into a `BinOp`.
pub(crate) fn resolve_binop(op: &str) -> Option<BinOp> {
    match op {
        "+" => Some(BinOp::Add),
        "-" => Some(BinOp::Sub),
        "*" => Some(BinOp::Mul),
        "/" => Some(BinOp::Div),
        "%" => Some(BinOp::Mod),
        "**" | "^" => Some(BinOp::Pow),
        "==" => Some(BinOp::Eq),
        "!=" => Some(BinOp::Ne),
        "<" => Some(BinOp::Lt),
        "<=" => Some(BinOp::Le),
        ">" => Some(BinOp::Gt),
        ">=" => Some(BinOp::Ge),
        "&&" | "and" => Some(BinOp::And),
        "||" | "or" => Some(BinOp::Or),
        "implies" => Some(BinOp::Implies),
        _ => None,
    }
}

/// Enforce spec §5.1: "modulo is `Int % Int -> Int` ONLY".
///
/// Returns `true` only when both operands are `Type::Int`.  All other shapes
/// (`Real`, `Scalar{Q}`, `Bool`, …) are rejected.
///
/// This is a pure predicate co-located with `resolve_binop` / `infer_binop_type`
/// so it can be unit-tested independently of the compiler pipeline.  Diagnostic
/// *emission* lives in `crates/reify-compiler/src/expr.rs` (the only site with a
/// `&mut Vec<Diagnostic>` sink), following the same split used for the Pow guard
/// (task-3805 / `E_NONINT_EXP_ON_DIMENSIONED`).
///
/// The PRD-prose mnemonic is `E_MODULO_REQUIRES_INT` (severity `E_` → Error).
pub(crate) fn modulo_operands_are_int(left: &Type, right: &Type) -> bool {
    matches!(left, Type::Int) && matches!(right, Type::Int)
}

/// Enforce PRD §7.1: ORDER ops (`<`, `<=`, `>`, `>=`) require both operands
/// to be orderable scalar kinds: `Type::Int`, `Type::Scalar { .. }`, or
/// `Type::ScalarParam(_)`.
///
/// `Type::ScalarParam(_)` is the dimension-parametric scalar `Scalar<Q>` produced
/// inside dimension-kinded generic fn signatures (e.g. `std.fields::threshold`'s
/// `sample(f, p) > value` over `Scalar<Q>`).  It is a genuine, well-formed scalar
/// — comparing `Scalar<Q>` against `Scalar<Q>` is a valid order comparison — so it
/// is accepted here rather than skipped in the caller's gradualism early-return:
/// accepting in the predicate still lets a bad *sibling* operand (e.g.
/// `Tensor > Scalar<Q>`) be flagged.
///
/// All other types — Bool, String, Enum, Vector, Point, Tensor, Matrix, List,
/// and compound types — produce `Value::Undef` at runtime for order comparisons
/// and are therefore rejected at compile time.
///
/// This is a pure predicate co-located with `modulo_operands_are_int` /
/// `is_comparison_op`.  Diagnostic emission lives in
/// `crates/reify-compiler/src/expr.rs` (`emit_comparison_operand_diagnostics`).
///
/// The PRD-prose mnemonic is `E_CmpOperandKind` (severity `E_` → Error).
pub(crate) fn is_orderable_scalar(ty: &Type) -> bool {
    matches!(ty, Type::Int | Type::Scalar { .. } | Type::ScalarParam(_))
}

/// Enforce PRD §7.1: EQUALITY ops (`==`, `!=`) require both operands to be
/// equatable kinds: `Type::Bool`, `Type::Int`, `Type::String`,
/// `Type::Scalar { .. }`, or `Type::Enum(_)`.
///
/// Aggregate/structural kinds — Vector, Point, Tensor, Matrix, List, etc. —
/// produce `Value::Undef` at runtime for equality comparisons and are rejected.
///
/// NOTE: Enum equality is intentionally PRESERVED here.  `Enum == Enum` is the
/// guarded-declaration idiom `where shape == Shape.Round { ... }` used in
/// committed examples (m5_guarded_enum.ri etc.) and `eval_eq` returns a defined
/// `Bool` for Enum operands.  Rejecting it would break the build with no
/// in-scope fix — §3.3's rationale is tensor-specific.
///
/// This is a pure predicate co-located with `modulo_operands_are_int` /
/// `is_comparison_op`.  Diagnostic emission lives in
/// `crates/reify-compiler/src/expr.rs` (`emit_comparison_operand_diagnostics`).
///
/// The PRD-prose mnemonic is `E_CmpOperandKind` (severity `E_` → Error).
///
/// NOTE: `Type::Frame(_)` is also accepted.  `Frame3 == Frame3` (and `!=`) is
/// the structural port-selector identity idiom used in forall predicates, e.g.
/// `p.p @ face("mount") != p.p @ face("side")`.  `Value::Frame` has a
/// well-defined `PartialEq` impl (compares origin + basis), so this is a
/// semantically valid equality comparison.  Rejecting it would break existing
/// ad-hoc-selector patterns that compile and run correctly today.
pub(crate) fn is_equatable_kind(ty: &Type) -> bool {
    matches!(
        ty,
        Type::Bool
            | Type::Int
            | Type::String
            | Type::Scalar { .. }
            // Dimension-parametric scalar `Scalar<Q>` (see is_orderable_scalar): a
            // well-formed scalar from dimension-kinded generic fns, equatable like
            // any other scalar.
            | Type::ScalarParam(_)
            | Type::Enum(_)
            | Type::Frame(_)
    )
}

/// Returns `true` if `expr` is a syntactic literal zero as defined in §7.2:
///
/// - `NumberLiteral { value == 0.0 }` — covers both `0` (`is_real:false`) and
///   `0.0` (`is_real:true`).
/// - `UnOp { op: "-", operand }` where `operand` is itself a syntactic zero
///   (recursive) — covers `-0`, `-0.0`, and double-negated forms like `--0`.
///
/// HARD BOUND: a constant-folded zero written as `1 - 1` is an
/// `ExprKind::BinOp`, NOT a `NumberLiteral`, so it returns `false` here.
/// This preserves the §7.2 contract that coercion applies only to syntactic
/// literal zeros, not to computed expressions that happen to evaluate to zero.
///
/// Colocated with `is_comparison_op` / `modulo_operands_are_int` as a pure,
/// unit-testable predicate; diagnostic emission / rewrite lives in
/// `expr.rs::compile_binop` (task-4485/β).
pub(crate) fn is_syntactic_zero_literal(expr: &reify_ast::Expr) -> bool {
    match &expr.kind {
        reify_ast::ExprKind::NumberLiteral { value, .. } => *value == 0.0,
        reify_ast::ExprKind::UnOp { op, operand } if op == "-" => {
            is_syntactic_zero_literal(operand)
        }
        _ => false,
    }
}

/// The signed integer a `^` exponent is written as, or `None` when it is not
/// an integer literal: an `is_real: false` `NumberLiteral`, or a unary `-`
/// over one. `^` binds tighter than unary `-`, so `5mm ^ -2` parses as
/// `5mm ^ (-2)` and its exponent arrives as `UnOp{"-", NumberLiteral{2}}`.
///
/// Shared by the two `^` refinements in the binary-operator arm of
/// `expr.rs::compile_expr_guarded_with_expected_inner`: the concrete
/// dimensioned-Scalar base and the `Scalar<Q>` base
/// ([`scalar_param_pow_result`]).
pub(crate) fn integer_literal_exponent(expr: &reify_ast::Expr) -> Option<i32> {
    match &expr.kind {
        reify_ast::ExprKind::NumberLiteral {
            value,
            is_real: false,
        } => Some(*value as i32),
        reify_ast::ExprKind::UnOp { op, operand } if op.as_str() == "-" => match &operand.kind {
            reify_ast::ExprKind::NumberLiteral {
                value,
                is_real: false,
            } => Some(-(*value as i32)),
            _ => None,
        },
        _ => None,
    }
}

/// The static type of `x ^ exponent` for `x : Scalar<param>` (a
/// `Type::ScalarParam`), or `None` when the result needs a compound dimension
/// of the parameter (Qⁿ for n ∉ {0, 1}, or an exponent that is not an integer
/// literal), which `Scalar<Q>` cannot express.
///
/// `x ^ 1` is `Scalar<Q>` and `x ^ 0` is dimensionless at every binding of Q
/// (`Real`, matching the concrete arm's dimensionless collapse). The caller
/// poisons a `None` with `DiagnosticCode::DimParamCompound`.
pub(crate) fn scalar_param_pow_result(param: &str, exponent: Option<i32>) -> Option<Type> {
    match exponent {
        Some(1) => Some(Type::ScalarParam(param.to_string())),
        Some(0) => Some(Type::dimensionless_scalar()),
        _ => None,
    }
}

/// Parse a string unary operator into a `UnOp`.
pub(crate) fn resolve_unop(op: &str) -> Option<UnOp> {
    match op {
        "-" => Some(UnOp::Neg),
        "!" | "not" => Some(UnOp::Not),
        _ => None,
    }
}

// --- Type inference for binary operations ---

/// Scalar-like operand for `*`/`/` static typing: `Int` or `Scalar{..}`.
///
/// `Real` is NOT a distinct `Type` variant — a `Real` literal types as
/// `Scalar{dimension: DIMENSIONLESS}` — so this predicate covers it for free.
fn is_mul_div_scalar_like(ty: &Type) -> bool {
    matches!(ty, Type::Int | Type::Scalar { .. })
}

/// Bare dimensionless number for `+`/`-` Complex widening: `Int` or
/// `Scalar{DIMENSIONLESS}` (a `Real` literal — see `is_mul_div_scalar_like`).
/// Narrower than `is_mul_div_scalar_like` on purpose: a DIMENSIONED `Scalar`
/// (e.g. `Scalar<Length>`) must NOT widen against a dimensionless `Complex`
/// (the runtime has no arm for it — `eval_add`/`eval_sub` in reify-expr only
/// promote `Value::Real`/`Value::Int`, never `Value::Scalar`, against
/// `Value::Complex`; see `is_dimensionless_complex`'s doc). Also the
/// dimension-preserving partner of `infer_mul_div_result`'s `ScalarParam`
/// arms: `Scalar<Q>` times or divided by one of these, and one of these times
/// `Scalar<Q>`, stays `Scalar<Q>`.
fn is_dimensionless_numeric(ty: &Type) -> bool {
    matches!(ty, Type::Int)
        || matches!(ty, Type::Scalar { dimension } if dimension.is_dimensionless())
}

/// Dimensionless `Complex` for `+`/`-` widening (see `is_dimensionless_numeric`).
///
/// A DIMENSIONED `Complex` (e.g. `Complex<Resistance>`) deliberately does NOT
/// match — the runtime's `guard_dimensionless_complex` (reify-expr) returns
/// `Value::Undef` for `Complex<Q> ± Real/Int` when `Q` is not dimensionless
/// (D3 policy), so the static side must not claim a result type there either.
fn is_dimensionless_complex(ty: &Type) -> bool {
    matches!(ty, Type::Complex(q) if matches!(q.as_ref(), Type::Scalar { dimension } if dimension.is_dimensionless()))
}

/// The dimensioned counterpart of `is_dimensionless_complex`: true only for a
/// `Complex` wrapping a non-dimensionless `Scalar` (e.g. `Complex<Length>`,
/// `Complex<Resistance>`). NOT a logical complement — a non-`Complex` type
/// (e.g. `Type::Int`, `Type::length()`, `Type::Error`) matches neither this
/// predicate nor `is_dimensionless_complex`.
fn is_dimensioned_complex(ty: &Type) -> bool {
    matches!(ty, Type::Complex(q) if matches!(q.as_ref(), Type::Scalar { dimension } if !dimension.is_dimensionless()))
}

/// A DIMENSIONED bare `Scalar` (e.g. `Scalar<Length>`), sibling of
/// `is_dimensioned_complex`. Direct counterpart of `is_dimensionless_numeric`
/// restricted to the `Scalar` variant (excludes `Int`) — used by
/// `add_sub_dimensioned_complex_reject`'s row-B clause (task 5219), where the
/// runtime `eval_add`/`eval_sub` (reify-expr) have NO `(Complex, Scalar)` arm
/// at all, so the dimension of the `Scalar` side is irrelevant to the reject.
fn is_dimensioned_scalar(ty: &Type) -> bool {
    matches!(ty, Type::Scalar { dimension } if !dimension.is_dimensionless())
}

/// True only when BOTH operands are `Complex` wrapping a concrete `Scalar`
/// quantity with DIFFERENT dimensions (e.g. `Complex<Length>` vs
/// `Complex<Mass>`) — used by `add_sub_dimensioned_complex_reject`'s row-C
/// clause (task 5219), where the runtime `eval_add`/`eval_sub` (reify-expr)
/// `(Complex, Complex)` arm returns `Value::Undef` when the two dimensions
/// differ. SAME-dimension `Complex<Q> ± Complex<Q>` is legitimate arithmetic
/// and must return `false` here. A `Complex` wrapping a non-`Scalar` inner
/// quantity (e.g. an unresolved `TypeParam`) also returns `false` —
/// gradualism: an unresolved inner quantity cannot be adjudicated a mismatch.
fn complex_complex_dimension_mismatch(left: &Type, right: &Type) -> bool {
    match (left, right) {
        (Type::Complex(lq), Type::Complex(rq)) => matches!(
            (lq.as_ref(), rq.as_ref()),
            (Type::Scalar { dimension: ld }, Type::Scalar { dimension: rd }) if ld != rd
        ),
        _ => false,
    }
}

/// Canonical rationale for the `+`/`-` dimensioned-Complex operand-kind
/// reject (tasks 5163, 5219) — `expr.rs`'s operand-kind guard and
/// `DiagnosticCode::ArithOperandKind`'s doc cross-reference here rather
/// than restate it.
///
/// `true` for any of THREE pairings, all of which the runtime
/// `eval_add`/`eval_sub` (reify-expr) evaluate to `Value::Undef` (D3 policy):
///
/// - **Row A** — a DIMENSIONED `Complex` and a bare dimensionless numeric
///   (`Int`/`Scalar{DIMENSIONLESS}`), in EITHER order: the runtime
///   `guard_dimensionless_complex` only promotes `Value::Real`/`Value::Int`
///   against a DIMENSIONLESS `Complex` (see `is_dimensionless_complex`'s doc
///   above).
/// - **Row B** — a DIMENSIONED `Complex` and ANY dimensioned `Scalar`, in
///   EITHER order: the runtime has NO `(Complex, Scalar)` arm at all, so the
///   `Scalar`'s dimension is irrelevant to the reject.
/// - **Row C** — two `Complex` operands wrapping concrete `Scalar`
///   quantities with DIFFERENT dimensions: the runtime `(Complex, Complex)`
///   arm returns `Value::Undef` when the dimensions differ. SAME-dimension
///   `Complex<Q> ± Complex<Q>` is legitimate arithmetic and stays `false`.
///
/// `Type::Error`/`Type::TypeParam` operands, and a `Complex` wrapping a
/// non-`Scalar` (unresolved) quantity, match none of the three rows above,
/// so gradualism holds structurally with no separate skip-set (contrast the
/// broader shared `is_gradual_operand`).
///
/// Pure and unit-tested in `operator_typing/tests.rs` (the
/// `add_sub_dimensioned_complex_reject_*`/`is_dimensioned_complex_*` tests);
/// poisoning `result_type` and emitting the diagnostic happen at the
/// `expr.rs` call site.
pub(crate) fn add_sub_dimensioned_complex_reject(left: &Type, right: &Type) -> bool {
    (is_dimensioned_complex(left) && is_dimensionless_numeric(right))
        || (is_dimensionless_numeric(left) && is_dimensioned_complex(right))
        || (is_dimensioned_complex(left) && is_dimensioned_scalar(right))
        || (is_dimensioned_scalar(left) && is_dimensioned_complex(right))
        || complex_complex_dimension_mismatch(left, right)
}

/// Single source of truth for BOTH the correct static result type of `*`/`/`
/// AND the runtime-supported/unsupported partition (task compiler-type-hygiene
/// β2, INV-COMP-3).
///
/// `Ok(ty)` — the operand-kind pair is one the runtime evaluator
/// (`eval_mul`/`eval_div` in `reify-expr`) has an INTENTIONAL arm for; `ty` is
/// the exact static result type for that arm. `Err(OperandKinds)` — no
/// intentional arm exists (a **structural**, kind-level `Value::Undef`, not a
/// data-dependent one like divide-by-zero); the caller (the `expr.rs`
/// operand-kind guard) poisons to `Type::Error` and emits
/// `DiagnosticCode::ArithOperandKind`. `Err(DimensionOverflow)` — the arm
/// exists but the combined dimension has an exponent that does not fit
/// `Rational`; the caller poisons and emits
/// `DiagnosticCode::DimensionExponentOverflow`, and the runtime arm yields
/// `Undef`. Unlike divide-by-zero, overflow is a static TYPE question: the
/// operand dimensions alone decide it. `Err(CompoundDimensionParam)` — the
/// pairing is runtime-legal at every binding of a dimension parameter, but
/// its result needs a compound dimension of that parameter (Q², Q·Length,
/// Q⁻¹, Q·P, Q/P) that `Scalar<Q>` cannot express; the caller poisons and
/// emits `DiagnosticCode::DimParamCompound`. That refusal is never
/// gradual-skipped, although `Type::ScalarParam` is a gradual operand
/// ([`is_gradual_operand`]): the skip defers what a binding of Q could still
/// make legal, and a compound result is compound at every binding. `^` on a
/// `Scalar<Q>` base follows the same rule through [`scalar_param_pow_result`].
/// This doc and spec §3.9.1 are the rule's home. `Err(InnerDimensions)` — a
/// matrix product whose left column count and right row count are both known and
/// differ, which the runtime arm evaluates to `Undef`.
///
/// Pinned row-for-row against the frozen runtime characterization suite:
/// `crates/reify-expr/tests/mul_div_runtime_truth_table.rs` (β1, task 5052).
/// Only that file's `INTENTIONAL` rows become `Ok`; `STRUCTURAL-Undef` rows
/// become `Err(OperandKinds)`. `DATA-DRIVEN-Undef` rows (divide-by-zero) are
/// excluded — they are a runtime VALUE question, not a static TYPE question.
///
/// Callers: `infer_binop_type`'s `Mul`/`Div` arm (below) delegates here
/// directly via `mul_div_result_or_placeholder`. `expr.rs`'s `compile_binop`
/// calls this function directly, exactly ONCE per `*`/`/` expression, and
/// threads the resulting `Result` through both `mul_div_result_or_placeholder`
/// (for the static result type) and the operand-kind guard's poison decision
/// (task compiler-type-hygiene β2 amendment round 3 — previously the guard
/// called this function a second, independent time). Keeping both concerns
/// sourced from ONE evaluation makes the static table structurally unable to
/// disagree with itself (mirrors the `modulo_operands_are_int` /
/// `is_orderable_scalar` predicate-here / emission-in-`expr.rs` split).
///
/// Aggregate "scale" arms (`Vector`/`Point`/`Tensor`/`Matrix` ⊗ scalar-like) recurse
/// this same function over the aggregate's quantity slot, mirroring the
/// runtime's `scale_components(.., eval_mul/eval_div, ..)`, which itself maps
/// `eval_mul`/`eval_div` over each component against the same "scalar"
/// operand — so a dimensioned "scalar" (e.g. `Scalar<Time>`) combines
/// dimensions with the quantity exactly as `Scalar ⊗ Scalar` would.
/// `Direction ⊗ scalar-like` (Mul only, either order) is the same recursion
/// with a dimensionless quantity, yielding `Vector3` (direction-typing C6).
///
/// The matrix products (`Matrix`/`Tensor<2>` × vector and × `Matrix`/`Tensor<2>`,
/// Mul only) take their shape from [`Rank2Shape`] and their quantity from the same
/// recursion. An operand of unseen shape is accepted and leaves the result's
/// shape unseen; the evaluator checks the real one.
pub(crate) fn infer_mul_div_result(
    op: BinOp,
    left: &Type,
    right: &Type,
) -> Result<Type, MulDivRefusal> {
    debug_assert!(
        matches!(op, BinOp::Mul | BinOp::Div),
        "infer_mul_div_result only handles BinOp::Mul/BinOp::Div, got {op:?}"
    );
    match (left, right) {
        // ── Numeric + Scalar core ────────────────────────────────────────────
        (Type::Int, Type::Int) => Ok(Type::Int),

        (Type::Scalar { dimension: ld }, Type::Scalar { dimension: rd }) => Ok(Type::Scalar {
            dimension: combined_dimension(op, ld, rd)?,
        }),

        // Scalar ⊗ Int: Int carries no dimension, so both Mul and Div preserve
        // the Scalar's dimension unchanged.
        (Type::Scalar { dimension }, Type::Int) => Ok(Type::Scalar {
            dimension: *dimension,
        }),
        // Int ⊗ Scalar: Mul is commutative with the above (preserve); Div is
        // the non-commutative reciprocal-dimension arm (`Int / Scalar<Time>`).
        (Type::Int, Type::Scalar { dimension }) => Ok(Type::Scalar {
            dimension: match op {
                BinOp::Mul => *dimension,
                BinOp::Div => combined_dimension(op, &DimensionVector::DIMENSIONLESS, dimension)?,
                _ => unreachable!(),
            },
        }),

        // ── ScalarParam(Q) — a dimension-generic fn's `Scalar<Q>` ────────────
        // Q is bound per call site and erased before evaluation (spec §3.9.1),
        // so a result is typeable only when it needs no compound dimension of Q:
        // - `Q ⊗ Int/Real` (both ops) and `Int/Real * Q` keep Q;
        // - `Q / Q` over ONE param is dimensionless at every binding of Q;
        // - every other pairing with an Int, Scalar or ScalarParam needs Q²,
        //   Q·Length, Q⁻¹, Q·P or Q/P, which `Scalar<Q>` cannot express
        //   (generic-user-functions PRD §11): `Err(CompoundDimensionParam)`.
        (Type::ScalarParam(q), other) if is_dimensionless_numeric(other) => {
            Ok(Type::ScalarParam(q.clone()))
        }
        (other, Type::ScalarParam(q)) if op == BinOp::Mul && is_dimensionless_numeric(other) => {
            Ok(Type::ScalarParam(q.clone()))
        }
        (Type::ScalarParam(l), Type::ScalarParam(r)) if op == BinOp::Div && l == r => {
            Ok(Type::dimensionless_scalar())
        }
        (Type::ScalarParam(_), Type::Int | Type::Scalar { .. } | Type::ScalarParam(_))
        | (Type::Int | Type::Scalar { .. }, Type::ScalarParam(_)) => {
            Err(MulDivRefusal::CompoundDimensionParam)
        }

        // ── Aggregate scale: Vector/Point/Tensor/Matrix ⊗ scalar-like ────────
        // `Aggregate / scalar-like` and `Aggregate * scalar-like` share one arm
        // (valid for both ops with the aggregate on the LEFT). The reverse
        // order (`scalar-like * Aggregate`) is Mul-only — Div has no
        // reverse-scale arm (non-commutative).
        (Type::Vector { n, quantity }, other) if is_mul_div_scalar_like(other) => {
            infer_mul_div_result(op, quantity, other).map(|q| Type::Vector {
                n: *n,
                quantity: Box::new(q),
            })
        }
        (other, Type::Vector { n, quantity })
            if op == BinOp::Mul && is_mul_div_scalar_like(other) =>
        {
            infer_mul_div_result(op, quantity, other).map(|q| Type::Vector {
                n: *n,
                quantity: Box::new(q),
            })
        }
        (Type::Point { n, quantity }, other) if is_mul_div_scalar_like(other) => {
            infer_mul_div_result(op, quantity, other).map(|q| Type::Point {
                n: *n,
                quantity: Box::new(q),
            })
        }
        (other, Type::Point { n, quantity })
            if op == BinOp::Mul && is_mul_div_scalar_like(other) =>
        {
            infer_mul_div_result(op, quantity, other).map(|q| Type::Point {
                n: *n,
                quantity: Box::new(q),
            })
        }
        (Type::Tensor { rank, n, quantity }, other) if is_mul_div_scalar_like(other) => {
            infer_mul_div_result(op, quantity, other).map(|q| Type::Tensor {
                rank: *rank,
                n: *n,
                quantity: Box::new(q),
            })
        }
        (other, Type::Tensor { rank, n, quantity })
            if op == BinOp::Mul && is_mul_div_scalar_like(other) =>
        {
            infer_mul_div_result(op, quantity, other).map(|q| Type::Tensor {
                rank: *rank,
                n: *n,
                quantity: Box::new(q),
            })
        }
        (Type::Matrix { m, n, quantity }, other) if is_mul_div_scalar_like(other) => {
            infer_mul_div_result(op, quantity, other).map(|q| Type::matrix(*m, *n, q))
        }
        (other, Type::Matrix { m, n, quantity })
            if op == BinOp::Mul && is_mul_div_scalar_like(other) =>
        {
            infer_mul_div_result(op, quantity, other).map(|q| Type::matrix(*m, *n, q))
        }

        // ── Direction ⊗ scalar-like — Mul only (direction-typing C6) ────────
        // A Direction scales as a dimensionless 3-vector; the quantity comes
        // from the partner. Direction division and Direction × non-scalar
        // stay `Err(OperandKinds)`.
        (Type::Direction, other) | (other, Type::Direction)
            if op == BinOp::Mul && is_mul_div_scalar_like(other) =>
        {
            infer_mul_div_result(op, &Type::dimensionless_scalar(), other).map(Type::vec3)
        }

        // ── Matrix products — Mul only ───────────────────────────────────────
        // The left operand is rank 2; a rank-1 Tensor on the right is a vector.
        (
            Type::Matrix { quantity: lq, .. }
            | Type::Tensor {
                rank: 2,
                quantity: lq,
                ..
            },
            Type::Vector { n, quantity: rq }
            | Type::Tensor {
                rank: 1,
                n,
                quantity: rq,
            },
        ) if op == BinOp::Mul => {
            let quantity = infer_mul_div_result(op, lq, rq)?;
            matrix_times_vector_type(Rank2Shape::of(left), *n, quantity)
        }
        (
            Type::Matrix { quantity: lq, .. }
            | Type::Tensor {
                rank: 2,
                quantity: lq,
                ..
            },
            Type::Matrix { quantity: rq, .. }
            | Type::Tensor {
                rank: 2,
                quantity: rq,
                ..
            },
        ) if op == BinOp::Mul => {
            let quantity = infer_mul_div_result(op, lq, rq)?;
            matrix_times_matrix_type(left, right, quantity)
        }

        // ── Complex(q) ────────────────────────────────────────────────────────
        // Complex×Complex and Complex×Scalar COMBINE dimensions (mul/div,
        // matching the Scalar⊗Scalar core); Complex×Int PRESERVES the
        // Complex's dimension (Int carries none to combine). Div requires
        // Complex on the LEFT (numerator) — no reverse arm, same
        // non-commutativity as the aggregate-scale Div arms above.
        (Type::Complex(lq), Type::Complex(rq)) => match (lq.as_ref(), rq.as_ref()) {
            (Type::Scalar { dimension: ld }, Type::Scalar { dimension: rd }) => {
                Ok(Type::complex(Type::Scalar {
                    dimension: combined_dimension(op, ld, rd)?,
                }))
            }
            _ => Err(MulDivRefusal::OperandKinds),
        },
        (Type::Complex(cq), Type::Scalar { dimension: sd }) => match cq.as_ref() {
            Type::Scalar { dimension: cd } => Ok(Type::complex(Type::Scalar {
                dimension: combined_dimension(op, cd, sd)?,
            })),
            _ => Err(MulDivRefusal::OperandKinds),
        },
        (Type::Scalar { dimension: sd }, Type::Complex(cq)) if op == BinOp::Mul => {
            match cq.as_ref() {
                Type::Scalar { dimension: cd } => Ok(Type::complex(Type::Scalar {
                    dimension: combined_dimension(op, cd, sd)?,
                })),
                _ => Err(MulDivRefusal::OperandKinds),
            }
        }
        (Type::Complex(cq), Type::Int) => Ok(Type::complex(cq.as_ref().clone())),
        (Type::Int, Type::Complex(cq)) if op == BinOp::Mul => {
            Ok(Type::complex(cq.as_ref().clone()))
        }

        // ── Transform(n) — Mul only, matching n required ────────────────────
        // `Transform × Vector -> Vector`, `Transform × Point -> Point`,
        // `Transform × Transform -> Transform` (row-9 pin). Order-sensitive:
        // there is no reverse (`Vector/Point/Transform × Transform`) arm —
        // Div is entirely unsupported for Transform (no runtime arm at all).
        (Type::Transform(n1), Type::Vector { n: n2, quantity }) if op == BinOp::Mul && n1 == n2 => {
            Ok(Type::Vector {
                n: *n2,
                quantity: quantity.clone(),
            })
        }
        (Type::Transform(n1), Type::Point { n: n2, quantity }) if op == BinOp::Mul && n1 == n2 => {
            Ok(Type::Point {
                n: *n2,
                quantity: quantity.clone(),
            })
        }
        (Type::Transform(n1), Type::Transform(n2)) if op == BinOp::Mul && n1 == n2 => {
            Ok(Type::Transform(*n1))
        }

        // Every other operand-kind pairing (an aggregate×aggregate that is not
        // a matrix product, such as Vector×Matrix, Matrix×Point or rank-1
        // Tensor×Vector; order-reversed Vector/Point×Transform;
        // List/String/Bool; non-commutative Div reversals;
        // and `Type::Applied`/`Type::StructureRef`/`Type::Union` nominal
        // struct/union types) has no runtime-intentional arm and is
        // INTENTIONALLY `Err(OperandKinds)`: none of these are in the
        // `is_gradual_operand` deferred set below, so they correctly
        // poison + emit `E_ArithOperandKind` rather than silently mistyping to
        // `Int`.
        _ => Err(MulDivRefusal::OperandKinds),
    }
}

/// Why [`infer_mul_div_result`] gives a `*`/`/` no static result type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MulDivRefusal {
    /// The runtime has no intentional arm for this operand-kind pair.
    OperandKinds,
    /// The combined dimension has an exponent that does not fit `Rational`.
    DimensionOverflow,
    /// The result needs a compound dimension of a dimension parameter.
    CompoundDimensionParam,
    /// A matrix product's inner extents are both known and differ. A vector
    /// right operand counts as one column, so its rows are its components.
    InnerDimensions { left_cols: usize, right_rows: usize },
}

/// The type of `matrix * vector` over cells of `quantity`: a vector with one
/// component per matrix row. A `matrix` of `None` and `components` of 0 are
/// extents the compiler could not see.
fn matrix_times_vector_type(
    matrix: Option<Rank2Shape>,
    components: usize,
    quantity: Type,
) -> Result<Type, MulDivRefusal> {
    refuse_unequal_inner_dimensions(
        matrix.map(|m| m.cols),
        (components > 0).then_some(components),
    )?;
    Ok(Type::Vector {
        n: matrix.map_or(0, |m| m.rows),
        quantity: Box::new(quantity),
    })
}

/// The type of the product of two rank-2 operands over cells of `quantity`. Two
/// `Tensor<2, N>` contract to a `Tensor<2, N>`; a `Matrix` operand makes the
/// product a `Matrix`, square or not (spec §5.1).
fn matrix_times_matrix_type(
    left: &Type,
    right: &Type,
    quantity: Type,
) -> Result<Type, MulDivRefusal> {
    let shapes = (Rank2Shape::of(left), Rank2Shape::of(right));
    refuse_unequal_inner_dimensions(shapes.0.map(|l| l.cols), shapes.1.map(|r| r.rows))?;
    let (Some(l), Some(r)) = shapes else {
        return Ok(rank2_type(None, quantity));
    };
    Ok(match (left, right) {
        (Type::Tensor { .. }, Type::Tensor { .. }) => Type::tensor(2, l.rows, quantity),
        _ => Type::matrix(l.rows, r.cols, quantity),
    })
}

/// `Err(InnerDimensions)` when both extents are known and differ.
fn refuse_unequal_inner_dimensions(
    left_cols: Option<usize>,
    right_rows: Option<usize>,
) -> Result<(), MulDivRefusal> {
    match (left_cols, right_rows) {
        (Some(left_cols), Some(right_rows)) if left_cols != right_rows => {
            Err(MulDivRefusal::InnerDimensions {
                left_cols,
                right_rows,
            })
        }
        _ => Ok(()),
    }
}

/// The dimension of `l op r` for `*`/`/`, or `DimensionOverflow` when an
/// exponent does not fit `Rational`.
fn combined_dimension(
    op: BinOp,
    l: &DimensionVector,
    r: &DimensionVector,
) -> Result<DimensionVector, MulDivRefusal> {
    match op {
        BinOp::Mul => l.checked_mul(r),
        BinOp::Div => l.checked_div(r),
        _ => unreachable!("combined_dimension only handles BinOp::Mul/BinOp::Div, got {op:?}"),
    }
    .ok_or(MulDivRefusal::DimensionOverflow)
}

/// Infer the result type of a binary operation given operand types.
pub(crate) fn infer_binop_type(op: BinOp, left: &Type, right: &Type) -> Type {
    // Anti-cascade guard (task-448): if either operand is already poisoned,
    // propagate Type::Error so downstream sites don't emit follow-on diagnostics.
    if left.is_error() || right.is_error() {
        return Type::Error;
    }
    // Gradualism propagation (task #4629, W5): an unresolved `TypeParam` operand
    // (e.g. a generic-`Structure` purpose-subject member access typed as
    // `TypeParam("StructureMember")`) must survive ARITHMETIC so the downstream
    // comparison/dimension guards keep early-returning on `TypeParam` instead of
    // adjudicating a spuriously-collapsed concrete type.  Without this, e.g.
    // `let m = subject.a - subject.b  let n = m * 2  constraint n > 0mm` typed
    // `n` as `Int` (the `BinOp::Mul` `_ => Type::Int` fallthrough below), so
    // `n > 0mm` produced a false `Int vs Scalar[m]` mismatch in a generic body.
    // Comparison/logical ops are unaffected: they return `Type::Bool` regardless,
    // and their operand guards handle the `TypeParam` gradualism case directly.
    if matches!(
        op,
        BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Mod | BinOp::Pow
    ) {
        if let Type::TypeParam(_) = left {
            return left.clone();
        }
        if let Type::TypeParam(_) = right {
            return right.clone();
        }
    }
    match op {
        BinOp::Eq
        | BinOp::Ne
        | BinOp::Lt
        | BinOp::Le
        | BinOp::Gt
        | BinOp::Ge
        | BinOp::And
        | BinOp::Or
        | BinOp::Implies => Type::Bool,
        // Same dimension required, EXCEPT: a bare dimensionless number
        // (`Int`/`Real`) widens against a dimensionless `Complex` (mirrors the
        // runtime's `guard_dimensionless_complex` in reify-expr's
        // eval_add/eval_sub). Needed for imaginary-literal sugar `n + mj`,
        // which desugars to `n + complex(0, m)` (reify-syntax
        // `lower_imaginary_literal`) — without this arm `w = 3 + 4j` statically
        // typed `Int` (bare `left.clone()`), silently discarding the whole
        // expression's Complex-ness (only surfaced once the β2 Mul/Div guard
        // started rejecting the resulting `Int / Complex` as
        // `E_ArithOperandKind` on e.g. `w / complex(1.0, 2.0)`). A DIMENSIONED
        // Complex operand does not widen — falls through to the unchanged
        // `left.clone()` fallback, same as before this arm existed.
        //
        // CLOSED (task compiler-type-hygiene follow-up 5163): this arm's
        // placeholder for a DIMENSIONED `Complex` + Int/Real is intentionally
        // UNCHANGED, mirroring the β2 Mul/Div arm's own `Int` placeholder —
        // the `expr.rs` `compile_binop` operand-kind guard overrides
        // `result_type` downstream instead. See
        // `add_sub_dimensioned_complex_reject`'s doc for the full rationale.
        //
        // SCOPE (code-review confirmation, task 5061 amendment pass): the
        // dimensionless-Complex widening arm above is intentionally folded
        // into β2 rather than split into a separate change — it is a direct
        // prerequisite for β2's own Mul/Div guard, needed to avoid a spurious
        // `E_ArithOperandKind` on the imaginary-literal-sugar path described
        // above (`w = 3 + 4j` followed by e.g. `w / complex(1.0, 2.0)`), so
        // it cannot be bisected away from the Mul/Div guard without
        // reintroducing that false positive.
        BinOp::Add | BinOp::Sub => {
            if is_dimensionless_complex(left) && is_dimensionless_numeric(right) {
                left.clone()
            } else if is_dimensionless_numeric(left) && is_dimensionless_complex(right) {
                right.clone()
            } else {
                left.clone()
            }
        }
        // Delegates to the single source of truth for both the correct static
        // result type and the runtime-supported/unsupported partition (β2,
        // INV-COMP-3) — see `infer_mul_div_result`'s doc. An `Err` collapses via
        // `mul_div_result_or_placeholder`, which propagates an
        // `is_gradual_operand` operand (`Error`/`TypeParam`/
        // `Projection`/`ScalarParam`) unchanged — so an unresolved or poisoned
        // operand survives arithmetic instead of leaking downstream as a
        // spuriously-concrete `Int` a later guard could misjudge — and
        // otherwise falls back to `Type::Int`, a placeholder the `expr.rs`
        // guard poisons + diagnoses (mirrors the Mod/Pow precedent).
        BinOp::Mul | BinOp::Div => {
            mul_div_result_or_placeholder(infer_mul_div_result(op, left, right), left, right)
        }
        BinOp::Mod => left.clone(),
        BinOp::Pow => left.clone(), // simplified for M1
    }
}

/// The operand-gradualism set: operand types too unresolved, or already
/// poisoned, to adjudicate, so a check defers on them instead of rejecting.
/// Shared by the Mul/Div operand-kind guard (the `expr.rs` skip check and this
/// file's `mul_div_result_or_placeholder` cascade below) and the `min`/`max`
/// argument check (`math_signatures::check_min_max_arg_types`): a change here
/// changes every one of them.
///
/// Matches four variants, each deferred for a different reason:
/// - `Type::Error` — already-poisoned (anti-cascade); takes priority over the
///   other three when an operand pair mixes kinds (see
///   `mul_div_result_or_placeholder`'s explicit `is_error` priority check,
///   which mirrors `infer_binop_type`'s own pre-match early-return).
/// - `Type::TypeParam(_)` — unresolved auto/generic type (task #4629 W5).
/// - `Type::Projection { .. }` — an unresolved trait-associated-type
///   reference (e.g. `P::MotionValue` inside a generic `structure def` that
///   declares `P`, before a concrete arg substitutes it). Matched broadly
///   (any `base`) because per `resolve_qualified_assoc_type`'s doc
///   (type_resolution.rs) that is the only shape reachable here — every
///   other base either normalizes to a concrete type or poisons to
///   `Type::Error` first.
/// - `Type::ScalarParam(_)` — a dimension-kinded generic param (`Scalar<Q>`
///   before `Q` substitutes). It defers only against partners
///   `infer_mul_div_result` cannot type: aggregates, `Complex` and
///   non-numeric kinds. Against an Int, Scalar or ScalarParam the pairing is
///   decided there, and a compound result is `Err(CompoundDimensionParam)`,
///   which no consumer gradual-skips.
///
/// `Type::Applied`/`Type::StructureRef`/`Type::Union` are deliberately NOT in
/// this set: they are concrete nominal/structural types the runtime has no
/// `eval_mul`/`eval_div` arm (nor numeric `min`/`max`) for regardless of
/// substitution, so every consumer rejects them rather than deferring.
pub(crate) fn is_gradual_operand(ty: &Type) -> bool {
    matches!(
        ty,
        Type::Error | Type::TypeParam(_) | Type::Projection { .. } | Type::ScalarParam(_)
    )
}

/// Resolves `infer_mul_div_result`'s `Result` to the concrete static
/// `Type` used both as `infer_binop_type`'s `Mul`/`Div` result (above) and,
/// via `expr.rs::compile_binop` calling this function directly, as the input
/// to the operand-kind guard's poison decision.
///
/// `Ok(ty)` passes through unchanged. `Err(DimensionOverflow)`,
/// `Err(CompoundDimensionParam)` and `Err(InnerDimensions)` are `Type::Error`.
/// `Err(OperandKinds)` collapses to the pre-β2 `Type::Int` placeholder (which
/// the `expr.rs` guard then poisons to
/// `Type::Error`), EXCEPT when an operand matches `is_gradual_operand`
/// above — then that operand's own type propagates unchanged instead, so an
/// unresolved/poisoned operand survives arithmetic rather than leaking
/// downstream as a spuriously-concrete `Int` a later guard could misjudge.
/// `Type::Error` takes priority when operands mix skip kinds, matching
/// `infer_binop_type`'s own pre-match early-return.
///
/// Regression pins in `operator_typing/tests.rs`:
/// `mul_div_result_or_placeholder_error_propagates_not_int`,
/// `_int_times_error_propagates_not_int`, `_type_param_propagates_not_int`,
/// `_int_times_type_param_propagates_not_int`, the `Projection` pins beside
/// them, and `_compound_dimension_param_is_error`. Integration-level symptom of the gap this
/// closes: `undef_literal_compile_tests::binary_with_undef_emits_no_unresolved_name_diagnostic`.
pub(crate) fn mul_div_result_or_placeholder(
    inferred: Result<Type, MulDivRefusal>,
    left: &Type,
    right: &Type,
) -> Type {
    match inferred {
        Ok(ty) => ty,
        Err(
            MulDivRefusal::DimensionOverflow
            | MulDivRefusal::CompoundDimensionParam
            | MulDivRefusal::InnerDimensions { .. },
        ) => Type::Error,
        Err(MulDivRefusal::OperandKinds) => {
            if left.is_error() || right.is_error() {
                Type::Error
            } else if is_gradual_operand(left) {
                left.clone()
            } else if is_gradual_operand(right) {
                right.clone()
            } else {
                Type::Int
            }
        }
    }
}

#[cfg(test)]
mod tests;
