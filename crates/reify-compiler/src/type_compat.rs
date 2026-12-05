use super::*;
use reify_ir::EnumDef;

// Facade re-export, and NOT an ownership claim: `reify_core::overload` is the
// normative home of these two, alongside the two tier predicates imported
// above. It survives only because `crate::expr`,
// `crate::compile_builder::entities_phase` and `crate::variant_construct`
// still reach them through `crate::type_compat`, and those three modules were
// outside #5689's scope. A NEW call site should import from
// `reify_core::overload` directly; the alias is expected to be retired once
// the three modules can be edited.
pub(crate) use reify_core::overload::{type_carries_trait_object, type_carries_type_param};

/// Returns `true` if `ty` is a scalar-like leaf type eligible as the `Q`
/// (quantity) side of Rules 2a/2b/2c.
///
/// The spec's "Q is a single value" framing covers the following leaf kinds:
/// plain primitives (`Bool`, `Int`, `Real`, `String`), dimensioned scalars
/// (`Scalar`), enumerations (`Enum`), type parameters (`TypeParam`),
/// user-defined structure references (`StructureRef`), trait objects
/// (`TraitObject`), and the geometry sentinel (`Geometry`).
///
/// Compound/aggregate types (`Vector`, `Tensor`, `Matrix`, `Point`, `List`,
/// `Set`, `Map`, `Option`, `Complex`, `Field`, `Range`, `Function`, `Frame`,
/// `Transform`, `Plane`, `Orientation`, `Axis`, `BoundingBox`) are NOT leaf
/// types and return `false`.
///
/// **Spec reference:** `docs/reify-language-spec.md` §3.3.1 (lines 295–329).
/// Specifically:
/// - Lines 298–301: `Scalar<Q: Dimension>` is defined as an independent rank-0
///   type without spatial dimensionality. Q must be a "Dimension" — a single
///   dimensioned value, not a compound/aggregate carrier of shape.
/// - Line 305: "**Tensor conversion:** `Scalar<Q>` converts implicitly to
///   `Tensor<0, N, Q>` for any `N`, and vice versa." This is the basis of
///   Rules 2a/2b; it only holds when Q is a leaf Dimension type.
/// - Lines 317–320: restates the alias relationship and notes
///   `Vector<N,Q> = Tensor<1,N,Q>`.
///
/// This allowlist (not a denylist) is intentional: future `Type` variants
/// default to *rejected* rather than default-admitted, forcing each new
/// variant to be explicitly evaluated against the spec's "Q is a Dimension /
/// single value" criterion before being added here.
///
/// `Type::Error` is excluded: the anti-cascade guard at the top of
/// `implicitly_converts_to` short-circuits before any leaf check is reached,
/// so Error inputs never arrive here.
fn is_scalar_like_leaf(ty: &Type) -> bool {
    matches!(
        ty,
        Type::Bool
            | Type::Int
            | Type::String
            | Type::Scalar { .. }
            | Type::Enum(_)
            | Type::TypeParam(_)
            | Type::StructureRef(_)
            | Type::TraitObject(_)
            | Type::Geometry
    )
}

pub fn implicitly_converts_to(from: &Type, to: &Type) -> bool {
    // Anti-cascade guard — asymmetric error-wildcard contract (task-448 / task-1918).
    //
    // PRODUCER side (`from.is_error()`): legitimate anti-cascade path. When the
    // producing expression already emitted a diagnostic, its Type::Error sentinel
    // must be accepted everywhere to suppress follow-on "type mismatch" reports at
    // downstream call sites (trait conformance, function-argument checks).
    //
    // CONSUMER side (`to.is_error()`): declared annotations are resolved via
    // `resolve_type_with_aliases`, which always falls back to a concrete type
    // (e.g. Type::dimensionless_scalar(), Type::StructureRef) — Type::Error never legitimately
    // appears as the expected/declared type. The debug_assert below catches any
    // call site that accidentally passes Error as `to` (a bug, not a cascade).
    // In release builds the short-circuit preserves cascade safety as a
    // belt-and-braces fallback (task-448 rationale).
    debug_assert!(
        !to.is_error(),
        "Type::Error must not appear on the consumer/target side of implicitly_converts_to \
         — declared annotations never resolve to the poison sentinel; \
         this indicates a bug at the call site (task-1918)"
    );
    if from.is_error() || to.is_error() {
        return true;
    }

    // Identity: same type always converts to itself.
    if from == to {
        return true;
    }

    match (from, to) {
        // Rule 1a: Vector<N,Q> -> Tensor<1,N,Q>
        (
            Type::Vector {
                n: vn,
                quantity: vq,
            },
            Type::Tensor {
                rank: 1,
                n: tn,
                quantity: tq,
            },
        ) => vn == tn && vq == tq,

        // Rule 1b: Tensor<1,N,Q> -> Vector<N,Q>
        (
            Type::Tensor {
                rank: 1,
                n: tn,
                quantity: tq,
            },
            Type::Vector {
                n: vn,
                quantity: vq,
            },
        ) => tn == vn && tq == vq,

        // Rule 2c: Tensor<0,M,Q> -> Tensor<0,N,Q>  (same Q, any N — N irrelevant for rank-0)
        //
        // Spec rationale: rank-0 tensors are semantically scalar-like; their N dimension
        // carries no indexable information. By transitivity of Rules 2a/2b, if both
        // `Q → Tensor<0,M,Q>` and `Q → Tensor<0,N,Q>` hold, direct
        // `Tensor<0,M,Q> → Tensor<0,N,Q>` must also hold. Without this rule a trait
        // requiring `Tensor<0,5,Q>` would reject a structure providing `Tensor<0,3,Q>`
        // despite them being semantically identical.
        //
        // Guard: `is_scalar_like_leaf(q1)` mirrors the leaf-Q guard on Rules 2a/2b.
        // The transitivity argument only holds when Rules 2a/2b themselves fire (i.e.
        // when Q is a scalar-like leaf). Compound-Q pairs (e.g. Vector, Point) are
        // rejected consistently with Rules 2a/2b. Checking q1 alone is sufficient;
        // `q1 == q2` implies q2 is the same leaf.
        (
            Type::Tensor {
                rank: 0,
                quantity: q1,
                ..
            },
            Type::Tensor {
                rank: 0,
                quantity: q2,
                ..
            },
        ) if is_scalar_like_leaf(q1) => q1 == q2,

        // Rule 2a: Q -> Tensor<0,_,Q>  (N is irrelevant for rank-0)
        //
        // Guard: `from_ty` must be a scalar-like leaf type — see `is_scalar_like_leaf`.
        // Compound/aggregate types are excluded: the spec's "Q is a single value" framing
        // covers only leaf kinds (Bool, Int, Real, String, Scalar, Enum, TypeParam,
        // StructureRef, TraitObject, Geometry). Rule 2c (above) handles Tensor<0>↔Tensor<0>.
        (
            from_ty,
            Type::Tensor {
                rank: 0,
                quantity: tq,
                ..
            },
        ) if is_scalar_like_leaf(from_ty) => from_ty == tq.as_ref(),

        // Rule 2b: Tensor<0,_,Q> -> Q  (N is irrelevant for rank-0)
        //
        // Guard: `to_ty` must be a scalar-like leaf type — see `is_scalar_like_leaf`.
        (
            Type::Tensor {
                rank: 0,
                quantity: tq,
                ..
            },
            to_ty,
        ) if is_scalar_like_leaf(to_ty) => tq.as_ref() == to_ty,

        // Rule 3: Tensor<2,N,Q> -> Matrix<N,N,Q>  (one-way, square matrices only)
        // Note: Matrix->Tensor is NOT allowed; the default `false` arm handles that.
        (
            Type::Tensor {
                rank: 2,
                n: tn,
                quantity: tq,
            },
            Type::Matrix {
                m,
                n: mn,
                quantity: mq,
            },
        ) => tn == m && tn == mn && tq == mq,

        _ => false,
    }
}

/// Check if an argument type is compatible with a declared parameter/annotation type.
///
/// Returns `true` when `arg_ty` can be used where `param_ty` is declared, under
/// any of the following rules:
/// - **Identity**: `param_ty == arg_ty` (delegated to `implicitly_converts_to`).
/// - **Int→Real widening**: whole-number literals parse as `Int` and must be
///   accepted where `Real` is annotated (e.g. `let x : Real = 42` at
///   `conformance.rs:591`).
/// - **Bidirectional implicit conversions**: calls `implicitly_converts_to` in
///   **both** directions (`param→arg` and `arg→param`), so the explicitly
///   one-way Rule 3 (`Tensor<2,N,Q>→Matrix<N,N,Q>`) appears symmetric here.
///   This is intentional for trait-let-binding annotation checks
///   (`conformance.rs:591`), where either annotation direction must be accepted.
///
/// # When to use `implicitly_converts_to` directly
///
/// **Use `implicitly_converts_to` directly when direction matters:**
/// - Trait member conformance (`conformance.rs:384`): producer type must convert
///   *to* the trait's declared type — direction is fixed.
/// - Field composition (`functions.rs:289`): inner codomain must convert *to*
///   outer domain — direction is fixed.
///
/// Using `type_compatible` at those sites would silently accept
/// `Matrix<3,3,Q>→Tensor<2,3,Q>` even though Rule 3 is one-way.
///
/// # Error-wildcard contract (task-448 / task-1918)
///
/// `arg_ty.is_error()` is the **producer-side** anti-cascade path: when the
/// argument expression already emitted a diagnostic, its Type::Error sentinel
/// must be accepted to suppress follow-on "type mismatch" reports.
///
/// `param_ty.is_error()` **must never legitimately occur**: production call sites
/// pass types that originate from `resolve_type_with_aliases`, which always falls
/// back to a concrete type (e.g. `Type::dimensionless_scalar()`, `Type::StructureRef`) and never
/// returns `Type::Error`. The debug_assert below catches any future regression,
/// including the two recursive calls in the body below (both safe by the same
/// invariants). In release builds the short-circuit preserves cascade safety as
/// a belt-and-braces fallback (task-448 rationale).
pub fn type_compatible(param_ty: &Type, arg_ty: &Type) -> bool {
    // Producer-side anti-cascade guard (task-448 / task-1918): asymmetric contract.
    // See doc comment above for full rationale.
    debug_assert!(
        !param_ty.is_error(),
        "Type::Error must not appear on the param/expected side of type_compatible \
         — declared annotations never resolve to the poison sentinel; \
         this indicates a bug at the call site (task-1918)"
    );
    if param_ty.is_error() || arg_ty.is_error() {
        return true;
    }
    // Allow Int→dimensionless-scalar widening coercion
    if let (Type::Scalar { dimension }, Type::Int) = (param_ty, arg_ty)
        && dimension.is_dimensionless()
    {
        return true;
    }
    // PRD §4.4 (task 4117 β): Selector(_) arg coerces ONE-DIRECTIONALLY to a
    // List<Geometry> param. The rule is directional: a selector may be passed
    // where a List<Geometry> is declared, but a List<Geometry> must NOT satisfy
    // a Selector-typed param.
    //
    // This guard lives here (not in `implicitly_converts_to`) because
    // `type_compatible` calls `implicitly_converts_to` BIDIRECTIONALLY below;
    // adding it there would wrongly accept `List<Geometry>` at a Selector param
    // (mirrors the same design decision made for Tensor→Matrix, Rule 3 — also
    // one-directional and placed here rather than in `implicitly_converts_to`).
    //
    // NOTE: `Type::AnySelector` is intentionally excluded from this match.
    // Kind-agnostic selector params resolve to node-sets via task 4092 (a
    // kind-uniform path), NOT via List<Geometry> widening — so there is no
    // valid `(Type::List<Geometry>, Type::AnySelector)` coercion at present.
    // If a List<Geometry> path for agnostic selectors is ever needed, extend
    // the match deliberately to `Type::Selector(_) | Type::AnySelector`.
    if let (Type::List(inner), Type::Selector(_)) = (param_ty, arg_ty)
        && matches!(inner.as_ref(), Type::Geometry)
    {
        return true;
    }
    // PRD §4.2/§11.1 (task 4369/A2): a kind-agnostic `AnySelector` param accepts
    // any concrete selector argument (Face, Edge, Body — and Vertex once A1 lands),
    // ONE-DIRECTIONALLY. A single-kind `Selector(k)` param must NOT accept an
    // agnostic arg (see test step-3(e)).
    //
    // This guard lives here (not in `implicitly_converts_to`) for the same reason
    // as the List<Geometry> rule above: `type_compatible` calls
    // `implicitly_converts_to` in BOTH directions, so placing it there would also
    // accept the reverse (a concrete-kind param accepting an agnostic arg), which
    // would violate the one-directional PRD D3 requirement.
    //
    // Identity (AnySelector vs AnySelector) is already covered by
    // `implicitly_converts_to`'s `from == to` short-circuit below.
    if matches!((param_ty, arg_ty), (Type::AnySelector, Type::Selector(_))) {
        return true;
    }
    // Bidirectional implicit tensor/vector/matrix conversions
    if implicitly_converts_to(param_ty, arg_ty) || implicitly_converts_to(arg_ty, param_ty) {
        return true;
    }
    false
}

/// Enum-base compatibility for a (already type-arg-substituted) generic-enum
/// payload field type against a supplied, D1/F-Mono-erased enum value type
/// (task γ #4031, PRD §5 D3 conservative-skip / recursive-field tolerance).
///
/// Under erasure (§7.1: "resolved args live only in the per-site substitution
/// map, never on the persisted `Type` or `Value`"), a constructed
/// enum-variant value's `result_type` is ALWAYS the bare `Type::Enum(name)` —
/// it never carries type args, even when the enum is generic. So a
/// recursive/applied payload field — e.g. `left: Tree<T>`, declared
/// `Type::Applied { name: "Tree", args: [TypeParam("T")] }` and substituted to
/// a CONCRETE `Type::Applied { "Tree", [Length] }` by a pinned annotation —
/// supplied a constructed `Leaf { .. }` child (`result_type = Type::Enum("Tree")`)
/// would spuriously fail raw [`type_compatible`], which has no Applied-vs-Enum
/// rule.
///
/// Returns `true` when `declared` is enum-shaped (`Type::Enum(n)` or
/// `Type::Applied { name: n, .. }` where `n` names a declared enum in
/// `enum_defs`) and `supplied` is `Type::Enum(n)` of the SAME base name `n`.
/// A differing base name (a genuine cross-enum mismatch) returns `false`,
/// unchanged from today. Type-ARG agreement for enum-typed payload fields is
/// the job of the inference/pin passes in `compile_variant_construct`, not
/// this predicate — it only tolerates the erasure gap, it does not re-check
/// args.
///
/// Bare `Type::Enum(n)` vs `Type::Enum(n)` (a non-generic recursive enum) is
/// already handled by `type_compatible`'s identity short-circuit; this helper
/// only changes behavior for the `Type::Applied` case, which `type_compatible`
/// cannot otherwise satisfy.
///
/// **Why the `enum_defs` membership check.** `Type::Applied { name, .. }` is
/// not enum-exclusive — a generic user-defined structure reference (e.g.
/// `Coupling<T>`) is represented the same way (see
/// `type_arg_applied_resolution_tests.rs`). Without confirming `name` is
/// actually a declared enum, a substituted generic-STRUCT-typed payload field
/// sharing a base name with an unrelated enum (a narrow name-collision edge
/// case) would be spuriously accepted against a supplied `Type::Enum` value
/// of that name. Gating on `enum_defs` membership closes that gap; a struct
/// value's own `result_type` is a `StructureRef`/`Applied`, never
/// `Type::Enum`, so this only ever matters for the declared (LHS) side.
pub(crate) fn enum_payload_compatible(
    declared: &Type,
    supplied: &Type,
    enum_defs: &[EnumDef],
) -> bool {
    match (base_enum_name(declared, enum_defs), supplied) {
        (Some(dn), Type::Enum(sn)) => dn == sn,
        _ => false,
    }
}

/// The base enum name `ty` denotes, if it denotes one at all: `Some(n)` for a
/// bare `Type::Enum(n)` and for a `Type::Applied { name: n, .. }` whose `n`
/// names a declared enum in `enum_defs`; `None` otherwise.
///
/// This is the SINGLE oracle for "which enum is this type, ignoring the
/// D1/F-Mono erasure gap between the bare and applied spellings". Both
/// [`enum_payload_compatible`] (the payload-field / declared-side guard) and the
/// ctor-conformance relation's enum arm in `type_acceptance.rs` route through
/// it, so the two cannot disagree about what counts as an applied enum.
///
/// **Why the `enum_defs` membership check.** `Type::Applied { name, .. }` is not
/// enum-exclusive — a generic user-defined structure reference (e.g.
/// `Coupling<T>`) is spelled the same way (see
/// `type_arg_applied_resolution_tests.rs`). Returning a name for those would let
/// a generic-STRUCT type be treated as an enum whenever it shares a base name
/// with an unrelated enum.
pub(crate) fn base_enum_name<'t>(ty: &'t Type, enum_defs: &[EnumDef]) -> Option<&'t str> {
    match ty {
        Type::Enum(name) => Some(name.as_str()),
        Type::Applied { name, .. } if enum_defs.iter().any(|e| e.name == *name) => {
            Some(name.as_str())
        }
        _ => None,
    }
}

/// Check that a function-param default expression's type is compatible with the
/// declared parameter type.
///
/// **Policy: strict equality, not bidirectional `type_compatible`.**
///
/// The definition-site default-expression check must be at least as strict as
/// the call-site check so that a default cannot synthesize an argument that an
/// explicit call would refuse, creating a type-system inconsistency.  Strict
/// equality is correct here because a struct-ctor default (e.g. `ElasticOptions()`)
/// already produces exactly the param's `StructureRef` type — so the check
/// passes without any relaxation.
///
/// Note: `try_default_padding`'s PREFIX check (whether the provided args match
/// the leading params) uses the same trait/type-param wildcard predicate as
/// `resolve_function_overload` — it is NOT strict equality.  Only this
/// definition-site default-expression-vs-param-type check is strict.
///
/// **Anti-cascade guard.** If either type is `Type::Error` (poison sentinel from
/// a failed `compile_expr`), silently accept — the root-cause diagnostic was
/// already emitted. Mirrors the same short-circuit in `implicitly_converts_to`
/// and `type_compatible` (task-448 / task-1918 cascade-safety contract).
///
/// Note: `param_ty` is always a concrete resolved type (never `Type::Error`) in
/// production — `resolve_type_expr_with_aliases` always falls back to `Type::dimensionless_scalar()`
/// on failure. The `param_ty.is_error()` branch is therefore dead code in practice
/// but is included for symmetry and belt-and-braces safety.
pub(crate) fn fn_param_default_compatible(param_ty: &Type, default_ty: &Type) -> bool {
    if param_ty.is_error() || default_ty.is_error() {
        return true;
    }
    param_ty == default_ty
}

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

// --- Constraint-instantiation arg type conformance ---

/// Predicate used by `expand_constraint_inst` (entity.rs) to validate that a
/// constraint instantiation argument's type conforms to the declared parameter
/// type. It rejects every pairing Rules 1–4 below do not accept.
///
/// The restated Int-for-Length ruling lives at
/// crates/reify-compiler/tests/harness_statement_semantics/constraint_arg_conformance_tests.rs::int_literal_for_length_param_is_constraint_arg_type_mismatch.
///
/// # Safety of non-numeric param types
///
/// Non-numeric param types (Geometry, aggregate structs, etc.) are handled
/// safely by the earlier rules, so Rule 5 never incorrectly rejects them:
///
/// - **Trait-typed params** (e.g. `param tolerance : GeometricTolerance`
///   resolving to `Type::TraitObject`) exit early at Rule 2 via
///   `type_carries_trait_object` — conformance for trait params is handled by
///   separate trait-checking machinery, not here.
/// - **Same-type non-numeric params** (e.g. `param actual : Geometry` with a
///   `Geometry`-typed arg) exit at Rule 3 via `type_compatible`'s identity
///   short-circuit (`from == to`).
/// - For a non-numeric param, Rule 5 therefore fires only for genuinely
///   cross-category pairs such as `Bool` or `String` passed where a
///   `Geometry`/struct param is declared — those are real errors and correctly
///   rejected.
///
/// This invariant is validated by the reify-compiler test suite (including
/// GD&T `Conforms` tolerancing fixtures that use trait-typed and
/// `Geometry`-typed params) — 3735 tests pass with zero false positives.
///
/// # Rules (applied in priority order)
///
/// 1. `param_ty.is_error() || arg_ty.is_error()` → **accept** (anti-cascade
///    guard; also prevents `type_compatible`'s `debug_assert!(!param_ty.is_error())`
///    from firing when a param type failed to resolve at def-compile time).
/// 2. `type_carries_type_param(param_ty) || type_carries_trait_object(param_ty)`
///    → **accept** (generic/trait params are resolved by separate
///    machinery; a bare structural comparison would false-positive on generic
///    constraint defs, e.g. `constraint def Foo<T>(x: T)`).
/// 3. `type_compatible(param_ty, arg_ty)` → **accept** (covers identity,
///    tensor/vector/matrix rules, `Int`→dimensionless-scalar widening, and
///    selector coercions — the common well-typed case).
/// 4. A `Type::ScalarParam(_)` on either side, with the other side a scalar
///    kind (`is_orderable_scalar`: `Type::Int | Type::Scalar{..} |
///    Type::ScalarParam(_)`) → **accept** (the D4-5 dimension-generic fence:
///    the dimension-generic machinery resolves it, not this check).
/// 5. Otherwise → **reject**: a cross-category mismatch (e.g. `Bool`, `String`
///    or `Enum(X)` vs `Length`), or a numeric pairing outside both Rule 3's
///    widening and the fence — a scalar of another dimension (task 5762, δ₂),
///    an `Int` at a dimensioned scalar param, or a scalar at an `Int` param
///    (task 10029).
pub(crate) fn constraint_arg_type_conforms(param_ty: &Type, arg_ty: &Type) -> bool {
    // Rule 1: Anti-cascade guard — either side poisoned → accept.
    // Also prevents `type_compatible`'s debug_assert!(!param_ty.is_error()) from
    // firing when a param's declared type failed to resolve at def-compile time.
    if param_ty.is_error() || arg_ty.is_error() {
        return true;
    }
    // Rule 2: Generic/trait-typed params — resolved by separate machinery; skip check.
    // `type_carries_type_param` catches TypeParam leaves (incl. inside List<T> etc.).
    // `type_carries_trait_object` catches TraitObject-carrying param types.
    if type_carries_type_param(param_ty) || type_carries_trait_object(param_ty) {
        return true;
    }
    // Rule 3: Standard structural compatibility (identity, tensor rules,
    // Int→dimensionless widening, Selector coercions). Handles the common case.
    if type_compatible(param_ty, arg_ty) {
        return true;
    }
    // Rule 4: The D4-5 fence — a `ScalarParam` against any scalar kind is
    // accepted, because the dimension-generic machinery resolves it, not this
    // check.
    let dimension_generic_meets_scalar = |generic: &Type, other: &Type| {
        matches!(generic, Type::ScalarParam(_)) && is_orderable_scalar(other)
    };
    if dimension_generic_meets_scalar(param_ty, arg_ty)
        || dimension_generic_meets_scalar(arg_ty, param_ty)
    {
        return true;
    }
    // Rule 5: Everything else is a mismatch (see Rules, item 5).
    false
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
/// `Value::Complex`; see `is_dimensionless_complex`'s doc).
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
/// broader Mul/Div `is_mul_div_gradualism_skip`).
///
/// Pure and unit-tested below (see the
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
/// operand dimensions alone decide it.
///
/// Pinned row-for-row against the frozen runtime characterization suite:
/// `crates/reify-expr/tests/mul_div_runtime_truth_table.rs` (β1, task 5052).
/// Only that file's `INTENTIONAL` rows become `Ok`; `STRUCTURAL-Undef`,
/// `degenerate-NOT-intentional`, and `Matrix-diagnostic` rows all become
/// `Err(OperandKinds)`. `DATA-DRIVEN-Undef` rows (divide-by-zero) are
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
/// Aggregate "scale" arms (`Vector`/`Point`/`Tensor` ⊗ scalar-like) recurse
/// this same function over the aggregate's quantity slot, mirroring the
/// runtime's `scale_components(.., eval_mul/eval_div, ..)`, which itself maps
/// `eval_mul`/`eval_div` over each component against the same "scalar"
/// operand — so a dimensioned "scalar" (e.g. `Scalar<Time>`) combines
/// dimensions with the quantity exactly as `Scalar ⊗ Scalar` would.
/// `Direction ⊗ scalar-like` (Mul only, either order) is the same recursion
/// with a dimensionless quantity, yielding `Vector3` (direction-typing C6).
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

        // ── ScalarParam(Q) — dimension-kinded generic fn params ──────────────
        // `Type::ScalarParam(name)` (`Scalar<Q>` inside a `fn f<Q: Dimension>`
        // body, before call-site substitution binds Q) is a genuine,
        // well-formed scalar whose dimension is merely unresolved — the same
        // treatment `emit_comparison_operand_diagnostics` (expr.rs) already
        // gives it for Cmp ops: accepted directly by the predicate, NOT
        // skipped via the `Type::Error`/`Type::TypeParam` gradualism early-
        // return. Mirrors the `Scalar ⊗ Int` / `Scalar ⊗ Scalar` arms above
        // for the two cases whose result IS representable without inventing
        // compound dimension-expression algebra:
        //
        // - `ScalarParam(Q) ⊗ Int`: Int carries no dimension → preserve Q
        //   (both ops; Int⊗Scalar precedent above).
        // - `ScalarParam(Q) ⊗ Scalar{DIMENSIONLESS}` (i.e. `Scalar<Q> * Real`,
        //   the `scale_q<Q: Dimension>(x: Scalar<Q>, k: Real) -> Scalar<Q> {
        //   x * k }` pattern pinned by
        //   `fn_generic_call_inference_tests::dim_param_scale_q_resolves_at_two_dimensions`
        //   and `examples/generics/dim_param.ri`): DIMENSIONLESS is the
        //   multiplicative identity for dimension algebra → preserve Q.
        //
        // `ScalarParam ⊗ ScalarParam` and `ScalarParam ⊗` a NON-dimensionless
        // concrete `Scalar` are deliberately left unhandled (fall through to
        // `Err(OperandKinds)` below): the combined dimension (e.g. "Q²" or "Q*Length")
        // is not representable by `ScalarParam`'s bare-name form. Extending
        // `ScalarParam` to carry a compound dimension expression is out of
        // scope for this fix.
        //
        // Unlike this function's OTHER `Err(OperandKinds)` pairings (genuine runtime-
        // unsupported operand kinds), this is a static REPRESENTATIONAL gap
        // only: the combination is always runtime-legal once `Q` is
        // substituted with a concrete dimension (e.g.
        // `fn area<Q: Dimension>(x: Scalar<Q>) { x * x }` computes a valid
        // `Q²`-dimensioned value at every call site). So the `expr.rs`
        // operand-kind guard's gradualism skip DOES bypass a bare
        // `Type::ScalarParam` operand for exactly this reason (task
        // compiler-type-hygiene β2 amendment round 3) — mirrors its
        // `TypeParam`/`Projection` skips; see the guard's doc comment for the
        // full rationale. `infer_binop_type`'s `Mul`/`Div` arm correspondingly
        // propagates the `ScalarParam` itself (not `Type::Int`) for this
        // `Err(OperandKinds)` case via `mul_div_result_or_placeholder` below, mirroring its
        // `Type::Projection` propagation, so the unresolved dimension
        // survives follow-on arithmetic instead of leaking as a spuriously-
        // concrete `Int`.
        (Type::ScalarParam(name), Type::Int) => Ok(Type::ScalarParam(name.clone())),
        (Type::Int, Type::ScalarParam(name)) if op == BinOp::Mul => {
            Ok(Type::ScalarParam(name.clone()))
        }
        (Type::ScalarParam(name), Type::Scalar { dimension }) if dimension.is_dimensionless() => {
            Ok(Type::ScalarParam(name.clone()))
        }
        (Type::Scalar { dimension }, Type::ScalarParam(name))
            if op == BinOp::Mul && dimension.is_dimensionless() =>
        {
            Ok(Type::ScalarParam(name.clone()))
        }

        // ── Aggregate scale: Vector/Point/Tensor ⊗ scalar-like ───────────────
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

        // ── Direction ⊗ scalar-like — Mul only (direction-typing C6) ────────
        // A Direction scales as a dimensionless 3-vector; the quantity comes
        // from the partner. Direction division and Direction × non-scalar
        // stay `Err(OperandKinds)`.
        (Type::Direction, other) | (other, Type::Direction)
            if op == BinOp::Mul && is_mul_div_scalar_like(other) =>
        {
            infer_mul_div_result(op, &Type::dimensionless_scalar(), other).map(Type::vec3)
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

        // Every other operand-kind pairing (aggregate×aggregate; degenerate
        // Tensor×Vector; order-reversed Vector/Point×Transform; Matrix in
        // either position; List/String/Bool; non-commutative Div reversals;
        // and `Type::Applied`/`Type::StructureRef`/`Type::Union` nominal
        // struct/union types) has no runtime-intentional arm and is
        // INTENTIONALLY `Err(OperandKinds)`: none of these are in the
        // `is_mul_div_gradualism_skip` deferred set below, so they correctly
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
        // `is_mul_div_gradualism_skip` operand (`Error`/`TypeParam`/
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

/// The Mul/Div "gradualism" skip-set: operand kinds that must be deferred
/// rather than adjudicated as runtime-unsupported. Single source of truth for
/// two decisions that previously lived in two independently-maintained copies
/// — the `expr.rs` operand-kind guard's skip check, and this file's
/// `mul_div_result_or_placeholder` `None`-collapse cascade below — kept in
/// lockstep only by convention until amendment round 4 factored both out to
/// this one predicate.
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
///   before `Q` substitutes). Unlike the other three this is a STATIC
///   REPRESENTATIONAL gap, not a runtime-unsupported one: `ScalarParam ⊗
///   ScalarParam` is always runtime-legal once substituted, `ScalarParam`
///   just can't represent the combined dimension yet (see
///   `infer_mul_div_result`'s `ScalarParam` arms for the full rationale).
///
/// `Type::Applied`/`Type::StructureRef`/`Type::Union` are deliberately NOT in
/// this set: they are concrete nominal/structural types the runtime has no
/// `eval_mul`/`eval_div` arm for regardless of substitution, so hard-erroring
/// on them (rather than silently mistyping to `Int`, the pre-β2 behavior) is
/// this task's purpose.
pub(crate) fn is_mul_div_gradualism_skip(ty: &Type) -> bool {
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
/// `Ok(ty)` passes through unchanged. `Err(DimensionOverflow)` is
/// `Type::Error`. `Err(OperandKinds)` collapses to the pre-β2
/// `Type::Int` placeholder (which the `expr.rs` guard then poisons to
/// `Type::Error`), EXCEPT when an operand matches `is_mul_div_gradualism_skip`
/// above — then that operand's own type propagates unchanged instead, so an
/// unresolved/poisoned operand survives arithmetic rather than leaking
/// downstream as a spuriously-concrete `Int` a later guard could misjudge.
/// `Type::Error` takes priority when operands mix skip kinds, matching
/// `infer_binop_type`'s own pre-match early-return.
///
/// Regression pins: `mul_div_result_or_placeholder_error_propagates_not_int`,
/// `_int_times_error_propagates_not_int`, `_type_param_propagates_not_int`,
/// `_int_times_type_param_propagates_not_int` below, plus the `Projection`/
/// `ScalarParam` pins nearby. Integration-level symptom of the gap this
/// closes: `undef_literal_compile_tests::binary_with_undef_emits_no_unresolved_name_diagnostic`.
pub(crate) fn mul_div_result_or_placeholder(
    inferred: Result<Type, MulDivRefusal>,
    left: &Type,
    right: &Type,
) -> Type {
    match inferred {
        Ok(ty) => ty,
        Err(MulDivRefusal::DimensionOverflow) => Type::Error,
        Err(MulDivRefusal::OperandKinds) => {
            if left.is_error() || right.is_error() {
                Type::Error
            } else if is_mul_div_gradualism_skip(left) {
                left.clone()
            } else if is_mul_div_gradualism_skip(right) {
                right.clone()
            } else {
                Type::Int
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::type_test_fixtures::{length_ty, mass_ty};

    // ── Selector conformance + Selector→List<Geometry> coercion (task 4117 / β) ─

    /// `type_compatible(Selector(Face), Selector(Face))` must be `true`.
    ///
    /// Relies on the existing identity short-circuit (line 78). Already passes;
    /// locked here as a regression guard.
    #[test]
    fn type_compatible_selector_same_kind_is_true() {
        use reify_core::ty::SelectorKind;
        assert!(
            type_compatible(
                &Type::Selector(SelectorKind::Face),
                &Type::Selector(SelectorKind::Face)
            ),
            "Selector(Face) param with Selector(Face) arg must be compatible"
        );
    }

    /// `type_compatible(Selector(Face), Selector(Edge))` must be `false`.
    ///
    /// Different kinds must be rejected. Already passes via default `_ => false`
    /// in `implicitly_converts_to`; locked here as a regression guard.
    #[test]
    fn type_compatible_selector_cross_kind_is_false() {
        use reify_core::ty::SelectorKind;
        assert!(
            !type_compatible(
                &Type::Selector(SelectorKind::Face),
                &Type::Selector(SelectorKind::Edge)
            ),
            "Selector(Face) param with Selector(Edge) arg must be incompatible"
        );
    }

    /// `type_compatible(List<Geometry>, Selector(Face))` must be `true`.
    ///
    /// PRD §4.4: a selector arg coerces to a `List<Geometry>` param (one-directional).
    /// RED until step-4 adds the explicit guard in `type_compatible`.
    #[test]
    fn type_compatible_list_geometry_param_with_selector_face_arg_is_true() {
        use reify_core::ty::SelectorKind;
        assert!(
            type_compatible(
                &Type::List(Box::new(Type::Geometry)),
                &Type::Selector(SelectorKind::Face)
            ),
            "List<Geometry> param with Selector(Face) arg must be compatible (PRD §4.4)"
        );
    }

    /// `type_compatible(List<Geometry>, Selector(Body))` must be `true`.
    ///
    /// Same rule for Body-kind selectors.
    /// RED until step-4 adds the explicit guard in `type_compatible`.
    #[test]
    fn type_compatible_list_geometry_param_with_selector_body_arg_is_true() {
        use reify_core::ty::SelectorKind;
        assert!(
            type_compatible(
                &Type::List(Box::new(Type::Geometry)),
                &Type::Selector(SelectorKind::Body)
            ),
            "List<Geometry> param with Selector(Body) arg must be compatible (PRD §4.4)"
        );
    }

    /// `type_compatible(List<Geometry>, Selector(Edge))` must be `true`.
    ///
    /// Symmetry check for the Edge selector kind: the `Selector(_)` wildcard in
    /// the coercion guard covers all three kinds; this test locks the Edge case
    /// explicitly alongside Face and Body to guard against future kind-specific
    /// narrowing of the guard.
    #[test]
    fn type_compatible_list_geometry_param_with_selector_edge_arg_is_true() {
        use reify_core::ty::SelectorKind;
        assert!(
            type_compatible(
                &Type::List(Box::new(Type::Geometry)),
                &Type::Selector(SelectorKind::Edge)
            ),
            "List<Geometry> param with Selector(Edge) arg must be compatible (PRD §4.4)"
        );
    }

    /// `type_compatible(Selector(Face), List<Geometry>)` must be `false`.
    ///
    /// One-directional: a `List<Geometry>` arg must NOT satisfy a `Selector`-typed
    /// param. Already passes (no rule admits this); locked here to prevent
    /// inadvertently adding the reverse direction.
    #[test]
    fn type_compatible_selector_param_with_list_geometry_arg_is_false() {
        use reify_core::ty::SelectorKind;
        assert!(
            !type_compatible(
                &Type::Selector(SelectorKind::Face),
                &Type::List(Box::new(Type::Geometry))
            ),
            "Selector(Face) param with List<Geometry> arg must be incompatible (one-directional)"
        );
    }

    /// `type_compatible(List<Real>, Selector(Face))` must be `false`.
    ///
    /// Only `List<Geometry>` coerces from a selector — other list element types
    /// must not be widened.
    #[test]
    fn type_compatible_list_real_param_with_selector_arg_is_false() {
        use reify_core::ty::SelectorKind;
        assert!(
            !type_compatible(
                &Type::List(Box::new(Type::dimensionless_scalar())),
                &Type::Selector(SelectorKind::Face)
            ),
            "List<Real> param with Selector(Face) arg must be incompatible (only List<Geometry> coerces)"
        );
    }

    // ── AnySelector compat (task 4369 / A2) ────────────────────────────────────
    //
    // Contract (PRD §4.2/D3): `type_compatible(AnySelector, Selector(k))` is
    // true for every concrete k (the agnostic param accepts all kinds).  The
    // rule is ONE-DIRECTIONAL: a single-kind param does NOT accept an agnostic
    // arg.  Non-selector arguments are also rejected.
    //
    // Tests (a)/(b)/(c) are RED until step-4 adds the rule in `type_compatible`.
    // Tests (d)/(e)/(f)/(g) are GREEN from pre-1 and serve as regression guards.

    /// (a) AnySelector param accepts a Face-kind selector arg.
    /// RED until step-4.
    #[test]
    fn type_compatible_any_selector_param_face_arg_is_true() {
        use reify_core::ty::SelectorKind;
        assert!(
            type_compatible(&Type::AnySelector, &Type::Selector(SelectorKind::Face)),
            "AnySelector param with Selector(Face) arg must be compatible (PRD §4.2/D3)"
        );
    }

    /// (b) AnySelector param accepts an Edge-kind selector arg.
    /// RED until step-4.
    #[test]
    fn type_compatible_any_selector_param_edge_arg_is_true() {
        use reify_core::ty::SelectorKind;
        assert!(
            type_compatible(&Type::AnySelector, &Type::Selector(SelectorKind::Edge)),
            "AnySelector param with Selector(Edge) arg must be compatible (PRD §4.2/D3)"
        );
    }

    /// (c) AnySelector param accepts a Body-kind selector arg.
    /// RED until step-4.
    #[test]
    fn type_compatible_any_selector_param_body_arg_is_true() {
        use reify_core::ty::SelectorKind;
        assert!(
            type_compatible(&Type::AnySelector, &Type::Selector(SelectorKind::Body)),
            "AnySelector param with Selector(Body) arg must be compatible (PRD §4.2/D3)"
        );
    }

    /// (d) AnySelector param rejects a non-selector arg.
    /// GREEN from pre-1 (no rule fires → falls through to false).
    #[test]
    fn type_compatible_any_selector_param_real_arg_is_false() {
        assert!(
            !type_compatible(&Type::AnySelector, &Type::dimensionless_scalar()),
            "AnySelector param with Real arg must be incompatible"
        );
    }

    /// (e) ONE-DIRECTIONAL: a single-kind param does NOT accept an agnostic arg.
    /// GREEN from pre-1 (no rule fires for this direction).
    #[test]
    fn type_compatible_face_selector_param_any_selector_arg_is_false() {
        use reify_core::ty::SelectorKind;
        assert!(
            !type_compatible(&Type::Selector(SelectorKind::Face), &Type::AnySelector),
            "Selector(Face) param with AnySelector arg must be incompatible (one-directional)"
        );
    }

    /// (f) Regression: single-kind cross-kind rejection unchanged.
    /// GREEN from pre-1 (exact-equality check is untouched).
    #[test]
    fn type_compatible_any_selector_regression_face_body_cross_kind_is_false() {
        use reify_core::ty::SelectorKind;
        assert!(
            !type_compatible(
                &Type::Selector(SelectorKind::Face),
                &Type::Selector(SelectorKind::Body)
            ),
            "Selector(Face) param with Selector(Body) arg must be incompatible (kind mismatch)"
        );
    }

    /// (g) Identity: AnySelector param with AnySelector arg is compatible.
    /// GREEN from pre-1 (from==to short-circuit in implicitly_converts_to).
    #[test]
    fn type_compatible_any_selector_identity_is_true() {
        assert!(
            type_compatible(&Type::AnySelector, &Type::AnySelector),
            "AnySelector param with AnySelector arg must be compatible (identity)"
        );
    }

    // type_compatible(dimensionless_scalar, Int) must return true (Int-widening
    // for the canonical dimensionless type). RED today: returns false (only
    // the (Type::dimensionless_scalar(), Type::Int) guard matches).
    #[test]
    fn type_compatible_dimensionless_scalar_accepts_int() {
        assert!(
            type_compatible(&Type::dimensionless_scalar(), &Type::Int),
            "dimensionless_scalar() should be compatible with Type::Int (Int-widening)"
        );
    }

    // ── constraint_arg_type_conforms (task 4546; task 5762, δ₂; task 10029) ──

    /// (gap) Bool passed where Length expected → false.
    /// This is the primary gap this task closes.
    #[test]
    fn constraint_arg_type_conforms_bool_for_length_is_false() {
        assert!(
            !constraint_arg_type_conforms(&length_ty(), &Type::Bool),
            "Bool passed as Length param must be rejected"
        );
    }

    /// (Int-for-Length rejected, task 10029) Int passed where Length expected → false.
    #[test]
    fn constraint_arg_type_conforms_int_for_length_is_false() {
        assert!(
            !constraint_arg_type_conforms(&length_ty(), &Type::Int),
            "Int passed as Length param must be rejected"
        );
    }

    /// (Scalar-at-Int rejected, task 10029) Length passed where Int expected → false.
    #[test]
    fn constraint_arg_type_conforms_length_arg_for_int_param_is_false() {
        assert!(
            !constraint_arg_type_conforms(&Type::Int, &length_ty()),
            "Length arg passed as Int param must be rejected"
        );
    }

    /// (Scalar-at-Int rejected, task 10029) dimensionless Real passed where Int
    /// expected → false. Rule 3's Int→dimensionless widening is one-way.
    #[test]
    fn constraint_arg_type_conforms_dimensionless_arg_for_int_param_is_false() {
        assert!(
            !constraint_arg_type_conforms(&Type::Int, &Type::dimensionless_scalar()),
            "dimensionless Real arg passed as Int param must be rejected"
        );
    }

    /// (Rule 3 widening kept) Int passed where a dimensionless Real param is
    /// declared → true.
    #[test]
    fn constraint_arg_type_conforms_int_for_dimensionless_is_true() {
        assert!(
            constraint_arg_type_conforms(&Type::dimensionless_scalar(), &Type::Int),
            "Int passed as dimensionless Real param must be accepted (Int widening)"
        );
    }

    /// (cross-dimension rejected, task 5762) Mass passed where Length expected → false.
    #[test]
    fn constraint_arg_type_conforms_mass_for_length_is_false() {
        assert!(
            !constraint_arg_type_conforms(&length_ty(), &mass_ty()),
            "Mass scalar passed as Length param must be rejected (cross-dimension)"
        );
    }

    /// (cross-dimension rejected, task 5762) dimensionless Real passed where
    /// Length expected → false.
    #[test]
    fn constraint_arg_type_conforms_dimensionless_for_length_is_false() {
        assert!(
            !constraint_arg_type_conforms(&length_ty(), &Type::dimensionless_scalar()),
            "dimensionless Real scalar passed as Length param must be rejected (cross-dimension)"
        );
    }

    /// (cross-dimension rejected, task 5762) Length passed where a dimensionless
    /// Real param is declared → false. The reverse direction of the case above.
    #[test]
    fn constraint_arg_type_conforms_length_for_dimensionless_is_false() {
        assert!(
            !constraint_arg_type_conforms(&Type::dimensionless_scalar(), &length_ty()),
            "Length scalar passed as dimensionless Real param must be rejected (cross-dimension)"
        );
    }

    /// (D4-5 fence) a dimension-generic `ScalarParam` arg passed where Length is
    /// declared → true. Guards against over-removing Rule 4.
    #[test]
    fn constraint_arg_type_conforms_scalar_param_arg_for_length_is_true() {
        assert!(
            constraint_arg_type_conforms(&length_ty(), &Type::ScalarParam("Q".into())),
            "ScalarParam arg passed as Length param must be accepted (dimension-generic fence)"
        );
    }

    /// (D4-5 fence) Length passed where a dimension-generic `ScalarParam` param
    /// is declared → true.
    #[test]
    fn constraint_arg_type_conforms_length_arg_for_scalar_param_is_true() {
        assert!(
            constraint_arg_type_conforms(&Type::ScalarParam("Q".into()), &length_ty()),
            "Length arg passed as ScalarParam param must be accepted (dimension-generic fence)"
        );
    }

    /// (D4-5 fence) Int passed where a dimension-generic `ScalarParam` param is
    /// declared → true.
    #[test]
    fn constraint_arg_type_conforms_int_arg_for_scalar_param_is_true() {
        assert!(
            constraint_arg_type_conforms(&Type::ScalarParam("Q".into()), &Type::Int),
            "Int arg passed as ScalarParam param must be accepted (dimension-generic fence)"
        );
    }

    /// (D4-5 fence) a dimension-generic `ScalarParam` arg passed where Int is
    /// declared → true. The fence accepts a `ScalarParam` on either side against
    /// any scalar kind.
    #[test]
    fn constraint_arg_type_conforms_scalar_param_arg_for_int_param_is_true() {
        assert!(
            constraint_arg_type_conforms(&Type::Int, &Type::ScalarParam("Q".into())),
            "ScalarParam arg passed as Int param must be accepted (dimension-generic fence)"
        );
    }

    /// (D4-5 fence, non-scalar side) Bool arg passed where a dimension-generic
    /// `ScalarParam` is declared → false. The fence needs a scalar kind on the
    /// other side; a `ScalarParam` alone does not accept.
    #[test]
    fn constraint_arg_type_conforms_bool_arg_for_scalar_param_is_false() {
        assert!(
            !constraint_arg_type_conforms(&Type::ScalarParam("Q".into()), &Type::Bool),
            "Bool arg passed as ScalarParam param must be rejected"
        );
    }

    /// (D4-5 fence, non-scalar side) a dimension-generic `ScalarParam` arg passed
    /// where Bool is declared → false. The reverse of the case above.
    #[test]
    fn constraint_arg_type_conforms_scalar_param_arg_for_bool_param_is_false() {
        assert!(
            !constraint_arg_type_conforms(&Type::Bool, &Type::ScalarParam("Q".into())),
            "ScalarParam arg passed as Bool param must be rejected"
        );
    }

    /// (identity) Length vs Length → true.
    #[test]
    fn constraint_arg_type_conforms_length_for_length_is_true() {
        assert!(
            constraint_arg_type_conforms(&length_ty(), &length_ty()),
            "Length vs Length must be accepted"
        );
    }

    /// (same-enum identity) Enum("Q") vs Enum("Q") → true.
    #[test]
    fn constraint_arg_type_conforms_same_enum_is_true() {
        let enum_q = Type::Enum("Q".to_string());
        assert!(
            constraint_arg_type_conforms(&enum_q, &enum_q),
            "Enum(Q) vs Enum(Q) must be accepted"
        );
    }

    /// (generic-param skip) TypeParam("T") in param position → true regardless of arg.
    #[test]
    fn constraint_arg_type_conforms_type_param_param_is_true() {
        assert!(
            constraint_arg_type_conforms(&Type::TypeParam("T".to_string()), &Type::Bool),
            "TypeParam-carrying param must be skipped (generic machinery handles it)"
        );
    }

    /// (Bool vs Bool) concrete identical non-numeric → true.
    #[test]
    fn constraint_arg_type_conforms_bool_for_bool_is_true() {
        assert!(
            constraint_arg_type_conforms(&Type::Bool, &Type::Bool),
            "Bool vs Bool must be accepted"
        );
    }

    /// (anti-cascade) Error on param side → true.
    #[test]
    fn constraint_arg_type_conforms_error_param_is_true() {
        assert!(
            constraint_arg_type_conforms(&Type::Error, &length_ty()),
            "Error param must be accepted (anti-cascade)"
        );
    }

    /// (anti-cascade) Error on arg side → true.
    #[test]
    fn constraint_arg_type_conforms_error_arg_is_true() {
        assert!(
            constraint_arg_type_conforms(&length_ty(), &Type::Error),
            "Error arg must be accepted (anti-cascade)"
        );
    }

    /// (cross-category rejected) String passed where Length expected → false.
    #[test]
    fn constraint_arg_type_conforms_string_for_length_is_false() {
        assert!(
            !constraint_arg_type_conforms(&length_ty(), &Type::String),
            "String passed as Length param must be rejected"
        );
    }
}
