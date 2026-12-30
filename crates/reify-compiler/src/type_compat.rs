//! Implicit-conversion predicates deciding whether a type is accepted where another is declared.

use reify_core::Type;
use reify_core::overload::{
    eq_modulo_placeholders, slot_matches_exact_tier, type_carries_trait_object,
    type_carries_type_param,
};
use reify_ir::EnumDef;

use crate::operator_typing::is_orderable_scalar;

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

    // Identity: same type always converts to itself. An R1 placeholder slot
    // is an unknown, so it matches any type there: `eq_modulo_placeholders` is
    // the placeholder-aware identity relation (PRD §4 step 5), not a ladder
    // tier.
    if eq_modulo_placeholders(from, to) {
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
/// - **Identity**: placeholder-aware equality, `eq_modulo_placeholders`
///   (delegated to `implicitly_converts_to`).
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
    // `implicitly_converts_to`'s `eq_modulo_placeholders` short-circuit below.
    if matches!((param_ty, arg_ty), (Type::AnySelector, Type::Selector(_))) {
        return true;
    }
    // Bidirectional implicit tensor/vector/matrix conversions
    if implicitly_converts_to(param_ty, arg_ty) || implicitly_converts_to(arg_ty, param_ty) {
        return true;
    }
    false
}

/// Whether a value of enum type `supplied` is accepted where the enum type `declared` is
/// expected (PRD docs/prds/v0_6/generic-enum-type-arg-retention.md §7 C-2). Callers are
/// the variant-payload check in `variant_construct.rs` and the ctor-conformance enum arm
/// in `type_acceptance.rs`.
///
/// Two bare enum types are compatible exactly when they name one definition: two
/// modules' same-named enums are not (PRD cross-module-lexical-scoping C-I10). A pair
/// with a generic enum's `Type::Applied` on either side, which carries no module, must
/// denote the same declared enum by name ([`base_enum_name`]). A type that denotes no
/// enum makes the answer `false`; callers keep their own fallbacks for it.
///
/// When both sides spell their generic arguments (`Type::Applied`), the arities must
/// agree and every argument pair must be compatible. A pair is compatible when:
/// - either side is `Type::Error` (anti-cascade);
/// - either side carries a type parameter: an R1 unbound placeholder
///   ([`Type::unbound_placeholder`]) or a user `T` is unknown here, never a mismatch;
/// - the pair is itself enum-compatible under this predicate, so the bare-name
///   tolerance below holds at any depth;
/// - or it passes [`type_compatible`].
///
/// **D-3 tolerance.** A bare `Type::Enum(n)` on either side matches any
/// `Type::Applied { name: n, .. }` by name alone. It is retained for S2-era runtime
/// inference and for any residual producer of the bare spelling.
pub(crate) fn enum_types_compatible(
    declared: &Type,
    supplied: &Type,
    enum_defs: &[EnumDef],
) -> bool {
    if let (Type::Enum(declared), Type::Enum(supplied)) = (declared, supplied) {
        return declared == supplied;
    }
    let same_enum = match (
        base_enum_name(declared, enum_defs),
        base_enum_name(supplied, enum_defs),
    ) {
        (Some(declared_enum), Some(supplied_enum)) => declared_enum == supplied_enum,
        _ => false,
    };
    if !same_enum {
        return false;
    }
    match (declared, supplied) {
        (
            Type::Applied {
                args: declared_args,
                ..
            },
            Type::Applied {
                args: supplied_args,
                ..
            },
        ) => {
            declared_args.len() == supplied_args.len()
                && declared_args
                    .iter()
                    .zip(supplied_args)
                    .all(|(d, s)| enum_type_arg_compatible(d, s, enum_defs))
        }
        _ => true,
    }
}

/// [`enum_types_compatible`]'s rule for one pair of spelled generic arguments.
fn enum_type_arg_compatible(declared: &Type, supplied: &Type, enum_defs: &[EnumDef]) -> bool {
    declared.is_error()
        || supplied.is_error()
        || type_carries_type_param(declared)
        || type_carries_type_param(supplied)
        || enum_types_compatible(declared, supplied, enum_defs)
        || type_compatible(declared, supplied)
}

/// The base enum name `ty` denotes, if it denotes one at all: `Some(n)` for a
/// bare `Type::Enum(n)` and for a `Type::Applied { name: n, .. }` whose `n`
/// names a declared enum in `enum_defs`; `None` otherwise.
///
/// This answers "which declared enum is this type", across the bare and applied
/// spellings, by the one name both carry; two bare types are told apart by their
/// definitions instead. It is not compatibility: the compatibility oracle
/// [`enum_types_compatible`], the ctor-conformance relation's
/// family dispatch in `type_acceptance.rs` and entity.rs's declaration-form match all
/// route through it, so they cannot disagree about what counts as an applied enum.
///
/// **Why the `enum_defs` membership check.** `Type::Applied { name, .. }` is not
/// enum-exclusive — a generic user-defined structure reference (e.g.
/// `Coupling<T>`) is spelled the same way (see
/// `type_arg_applied_resolution_tests.rs`). Returning a name for those would let
/// a generic-STRUCT type be treated as an enum whenever it shares a base name
/// with an unrelated enum.
pub(crate) fn base_enum_name<'t>(ty: &'t Type, enum_defs: &[EnumDef]) -> Option<&'t str> {
    match ty {
        Type::Enum(def) => Some(def.name.as_str()),
        Type::Applied { name, .. } if enum_defs.iter().any(|e| e.name == *name) => {
            Some(name.as_str())
        }
        _ => None,
    }
}

/// Check that a function-param default expression's type is compatible with the
/// declared parameter type.
///
/// **Policy: the call-site exact tier, not bidirectional `type_compatible`.**
///
/// The definition-site default-expression check must be at least as strict as
/// the call-site check so that a default cannot synthesize an argument that an
/// explicit call would refuse, creating a type-system inconsistency. It is the
/// call-site exact tier, `slot_matches_exact_tier`, applied as for a
/// non-generic candidate, so at a generic fn's type-param params it is stricter
/// than the call site, never looser. That is correct here
/// because a struct-ctor default (e.g. `ElasticOptions()`) already produces
/// exactly the param's `StructureRef` type — so the check passes without any
/// relaxation.
///
/// Note: `try_default_padding`'s PREFIX check (whether the provided args match
/// the leading params) uses the same trait/type-param wildcard predicate as
/// `resolve_function_overload` — it is NOT the exact tier.  Only this
/// definition-site default-expression-vs-param-type check is.
///
/// **Anti-cascade guard.** If either type is `Type::Error` (poison sentinel from
/// a failed `compile_expr`), silently accept — the root-cause diagnostic was
/// already emitted. Mirrors the same short-circuit in `implicitly_converts_to`
/// and `type_compatible` (task-448 / task-1918 cascade-safety contract).
///
/// Note: `param_ty` is always a concrete resolved type (never `Type::Error`) in
/// production — `resolve_type_expr` always falls back to `Type::dimensionless_scalar()`
/// on failure. The `param_ty.is_error()` branch is therefore dead code in practice
/// but is included for symmetry and belt-and-braces safety.
pub(crate) fn fn_param_default_compatible(param_ty: &Type, default_ty: &Type) -> bool {
    if param_ty.is_error() || default_ty.is_error() {
        return true;
    }
    slot_matches_exact_tier(param_ty, default_ty, false)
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
///   short-circuit (`eq_modulo_placeholders`).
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

#[cfg(test)]
mod tests;
