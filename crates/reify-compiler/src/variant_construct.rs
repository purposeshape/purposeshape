//! Field-set + payload-type checking and value assembly for brace-form
//! enum-variant construction `Variant { field: value, ... }` (task δ #3942).
//!
//! # Why a brace-only, variant-only resolution
//!
//! The construction surface is the BRACE form (F2-a, Leo-ratified 2026-05-27):
//! Reify structures and functions are instantiated/called with PARENS
//! (`Name(field: value)` / `Name(args)`), so `Name { field: value }` is
//! unambiguously a variant construction — there is no structure/fn collision to
//! disambiguate. The head therefore resolves by variant name alone, in two
//! rules (`resolve_variant_head`):
//!
//! 1. An annotation on the binding (`expected_type`, from a `let` or `param`
//!    site or a collection literal's element type) that names a nameable enum
//!    decides (#8879): the construction builds that enum's variant, or, when
//!    that enum does not declare it, is one
//!    [`DiagnosticCode::VariantNotInAnnotatedEnum`] error, even if another
//!    enum in scope declares the variant.
//! 2. Otherwise the first enum in `enum_defs` declaring the variant wins
//!    ([`EnumTable::declaring`]); `enum_defs` arrives in NS-P1 order (see
//!    `enums_phase::bind_resolution_enums`), so a module-local variant
//!    shadows a same-named prelude one, and within one tier the
//!    first-declared enum wins.
//!
//! # Checks
//!
//! - **Missing field** ([`DiagnosticCode::VariantMissingField`]): a field the
//!   variant declares was not supplied.
//! - **Unknown field** ([`DiagnosticCode::VariantUnknownField`]): a supplied
//!   field the variant does not declare (a bare/`Unit` variant declares none,
//!   so any supplied field is unknown).
//! - **Payload type** ([`DiagnosticCode::VariantPayloadType`]): a supplied
//!   field's value type is incompatible with the declared field type.
//!
//! # Value assembly
//!
//! When the field-set is valid and every field type-checks, an all-literal
//! construction folds to a literal `Value::Enum { type_name, variant, payload }`;
//! any other construction compiles to `CompiledExprKind::VariantCtor`
//! (reify-ir), which reify-expr evaluates into the same `Value::Enum`. The
//! payload is in the variant's DECLARATION order in both forms (PRD D6/Q4 — so
//! `content_hash`/`PartialEq`/`Ord` of the produced value are stable regardless
//! of construction-site field order).

use std::collections::{HashMap, HashSet};

use reify_core::overload::type_carries_type_param;
use reify_core::ty::Type;
use reify_core::{Diagnostic, DiagnosticCode, DiagnosticLabel, SourceSpan};
use reify_ir::{CompiledExpr, CompiledExprKind, EnumDef, EnumVariantDef, Value, VariantPayload};

use crate::poison::make_poison_literal;
use crate::type_args::substitute_type_params;
use crate::type_compat::{enum_types_compatible, type_compatible};
use crate::type_resolution::EnumTable;
use crate::type_unification::{type_mentions_conflicted_param, unify};

/// What a brace-form head `variant_name { .. }` resolves to.
enum VariantHead<'a> {
    /// The enum the construction builds, and its variant.
    Declared(&'a EnumDef, &'a EnumVariantDef),
    /// The binding's annotation names this enum, which lacks the variant.
    NotInAnnotatedEnum(&'a EnumDef),
    /// No nameable enum declares the variant.
    Unknown,
}

/// Resolve a brace-form head `variant_name { .. }` (see the module doc).
///
/// When `expected_type` names a nameable enum, that enum decides: it supplies
/// the variant, or the head is [`VariantHead::NotInAnnotatedEnum`]. Otherwise
/// the first declaring enum in `enum_defs` wins ([`EnumTable::declaring`]).
/// Spelling a variant is spelling its enum, so only the module's nameable enums
/// count in either rule.
fn resolve_variant_head<'a>(
    variant_name: &str,
    enum_defs: &'a EnumTable,
    expected_type: Option<&Type>,
) -> VariantHead<'a> {
    let declared_variant = |e: &'a EnumDef| {
        e.variants
            .iter()
            .find(|v| v.name == variant_name)
            .map(|v| VariantHead::Declared(e, v))
    };
    let annotated_enum = match expected_type {
        Some(Type::Enum(def)) => enum_defs.nameable().find(|e| e.is(def)),
        Some(Type::Applied { name, .. }) => enum_defs.nameable().find(|e| &e.name == name),
        _ => None,
    };
    match annotated_enum {
        Some(e) => declared_variant(e).unwrap_or(VariantHead::NotInAnnotatedEnum(e)),
        None => enum_defs
            .declaring(variant_name)
            .and_then(declared_variant)
            .unwrap_or(VariantHead::Unknown),
    }
}

/// The [`DiagnosticCode::VariantNotInAnnotatedEnum`] error for a head the
/// binding's `annotated` enum does not declare.
fn not_in_annotated_enum(variant_name: &str, annotated: &EnumDef, span: SourceSpan) -> Diagnostic {
    Diagnostic::error(format!(
        "variant '{}' is not declared by enum '{}', the binding's annotated type",
        variant_name, annotated.name
    ))
    .with_code(DiagnosticCode::VariantNotInAnnotatedEnum)
    .with_label(DiagnosticLabel::new(
        span,
        format!("not a variant of '{}'", annotated.name),
    ))
}

/// The error for a head no nameable enum declares.
fn unknown_variant(variant_name: &str, span: SourceSpan) -> Diagnostic {
    Diagnostic::error(format!(
        "unknown variant '{}': no enum in scope declares it",
        variant_name
    ))
    .with_label(DiagnosticLabel::new(span, "unknown variant"))
}

/// Resolve, field-check, and build a brace-form variant construction
/// `variant_name { compiled_fields }` into a [`CompiledExpr`].
///
/// `compiled_fields` are the already-compiled field value expressions in source
/// order (the recursion context lives in [`crate::expr`]); this helper resolves
/// the declaring enum and checks the supplied fields against the variant's
/// declared payload, emitting diagnostics on `diagnostics`.
pub(crate) fn compile_variant_construct(
    variant_name: &str,
    compiled_fields: &[(String, CompiledExpr)],
    enum_defs: &EnumTable,
    span: SourceSpan,
    diagnostics: &mut Vec<Diagnostic>,
    expected_type: Option<&Type>,
) -> CompiledExpr {
    // Anti-cascade (mirrors the EnumAccess unknown-enum arm): an unresolved
    // head poisons, so neither the field checks nor the binding site report
    // follow-on errors.
    let head = match resolve_variant_head(variant_name, enum_defs, expected_type) {
        VariantHead::Declared(enum_def, variant_def) => Ok((enum_def, variant_def)),
        VariantHead::NotInAnnotatedEnum(annotated) => {
            Err(not_in_annotated_enum(variant_name, annotated, span))
        }
        VariantHead::Unknown => Err(unknown_variant(variant_name, span)),
    };
    let (enum_def, variant_def) = match head {
        Ok(pair) => pair,
        Err(diagnostic) => return make_poison_literal(diagnostics, diagnostic),
    };
    let enum_name = enum_def.name.as_str();
    let constructed_type = Type::Enum(enum_def.def_ref());

    // Declared fields (declaration order). A bare/Unit variant declares none,
    // so its declared set is empty.
    let declared_fields: &[(String, Type)] = match &variant_def.payload {
        VariantPayload::Named(fields) => fields,
        VariantPayload::Unit => &[],
    };

    // Declared-field lookup table (name -> declared type), built ONCE and
    // reused by both the type-arg-inference loop and the payload-type check
    // below (amendment: the two loops previously each did their own
    // `declared_fields.iter().find(|(n, _)| n == field_name)` linear scan per
    // supplied field — an avoidable O(fields x declared) scan repeated twice).
    let declared_by_name: HashMap<&str, &Type> = declared_fields
        .iter()
        .map(|(name, ty)| (name.as_str(), ty))
        .collect();

    let supplied: HashSet<&str> = compiled_fields.iter().map(|(n, _)| n.as_str()).collect();

    // Baseline diagnostic count: any push by the field-set/type checks below
    // means THIS construction is invalid and the value must not be assembled.
    let checks_start = diagnostics.len();

    // Duplicate-field check: the grammar permits a repeated field name
    // syntactically (`Rect { width: 20mm, width: 10mm, height: 5mm }`), but the
    // value-assembly loop below takes the FIRST occurrence in declaration order
    // and would otherwise silently DROP the rest — a quiet correctness footgun
    // for a typo'd repeat. Flag every extra (2nd, 3rd, …) occurrence so a
    // duplicate is a hard error rather than a silent drop. Counted in the
    // checks region, so a duplicate also suppresses value assembly (the
    // construction is invalid).
    let mut seen_fields: HashSet<&str> = HashSet::new();
    for (field_name, _value) in compiled_fields {
        if !seen_fields.insert(field_name.as_str()) {
            diagnostics.push(
                Diagnostic::error(format!(
                    "variant '{}' has duplicate field '{}'",
                    variant_name, field_name
                ))
                .with_code(DiagnosticCode::VariantDuplicateField)
                .with_label(DiagnosticLabel::new(
                    span,
                    format!("duplicate field '{}'", field_name),
                )),
            );
        }
    }

    // Missing-field check: every declared field must be supplied.
    for (decl_name, _decl_ty) in declared_fields {
        if !supplied.contains(decl_name.as_str()) {
            diagnostics.push(
                Diagnostic::error(format!(
                    "variant '{}' is missing field '{}'",
                    variant_name, decl_name
                ))
                .with_code(DiagnosticCode::VariantMissingField)
                .with_label(DiagnosticLabel::new(
                    span,
                    format!("missing field '{}'", decl_name),
                )),
            );
        }
    }

    // Unknown-field check: every supplied field must be declared. A bare/Unit
    // variant has an empty declared set, so any supplied field is unknown
    // (handles `Point { x: 1mm }`). Missing + unknown can co-occur (e.g.
    // `Circle { diameter: 5mm }` is missing `radius` AND has unknown `diameter`).
    let declared_names: HashSet<&str> = declared_fields.iter().map(|(n, _)| n.as_str()).collect();
    for (field_name, _value) in compiled_fields {
        if !declared_names.contains(field_name.as_str()) {
            diagnostics.push(
                Diagnostic::error(format!(
                    "variant '{}' has no field '{}'",
                    variant_name, field_name
                ))
                .with_code(DiagnosticCode::VariantUnknownField)
                .with_label(DiagnosticLabel::new(
                    span,
                    format!("no field '{}'", field_name),
                )),
            );
        }
    }

    // ── Shared rationale (anchor comment) ──────────────────────────────────
    // Task γ #4031, PRD §5 D3. Two ways a construction's type params get
    // resolved, in strict priority order:
    //   1. Pinned annotation: the construction site's `expected_type` names
    //      THIS enum applied to exactly `enum_def.type_params.len()` args
    //      (e.g. `param r : Result<Force, String> = Ok { value: 5mm }`). The
    //      annotation is the user's explicit, authoritative say — it PINS
    //      every type param positionally and OVERRIDES payload-driven
    //      inference for the payload-type check below.
    //   2. Payload-driven inference (no pin): each supplied field's declared
    //      type-param leaves bind to the corresponding concrete value type
    //      via `unify`. When two fields disagree on the same param (e.g.
    //      `enum Pair<T> { Both { a: T, b: T } }` constructed
    //      `Both { a: 1mm, b: 1N }`), `unify` reports a conflict — but
    //      `subst` still ends up with SOME binding for that param (whichever
    //      field's `unify` call ran first), an ARBITRARY artifact of
    //      iteration order, not a meaningful inference. Downstream logic
    //      that would otherwise consult `subst` for a conflicted param must
    //      skip instead, since checking against an arbitrary binding would
    //      misreport the same root cause a second time.
    // A pin's binding is never arbitrary (it's the user's explicit
    // annotation), so pin-present skips inference entirely rather than
    // layering on top of it — see both skips below, which reference this
    // comment rather than restating it.
    //
    // `pin_subst` is computed FIRST (before the inference/conflict pass) so
    // that pass can be gated on its presence. Falls back to the
    // payload-inferred `subst` when `expected_type` is absent, unresolved
    // (e.g. `Type::Error` from an upstream diagnostic), for a different enum,
    // or arity-mismatched.
    let pin_subst: Option<HashMap<String, Type>> = expected_type.and_then(|ty| match ty {
        Type::Applied { name, args }
            if name == enum_name && args.len() == enum_def.type_params.len() =>
        {
            Some(
                enum_def
                    .type_params
                    .iter()
                    .zip(args.iter())
                    .map(|(tp, arg)| (tp.name.clone(), arg.clone()))
                    .collect(),
            )
        }
        _ => None,
    });

    // Type-argument inference (task γ #4031, PRD §5 D3): bind each supplied
    // field's declared type-param leaves to the corresponding concrete value
    // type via the reused `unify` machinery (the same conservative, single-pass
    // structural unification generic function-call inference uses for
    // `FnTypeArgConflict`, task 4231). Conservative + payload-driven: a
    // structural mismatch binds nothing (unify's contract) and is caught by
    // the payload-type check below once substituted; a same-param
    // double-binding conflict (`Err`) is a genuine construction-site error —
    // e.g. `enum Pair<T> { Both { a: T, b: T } }` constructed
    // `Both { a: 1mm, b: 1N }` binds `T` to `Length` from `a`, then conflicts
    // with `Force` from `b`. At most one diagnostic per param (`conflicted_params`
    // de-dup) — a 3rd+ field binding the same already-conflicted param would
    // otherwise cascade a diagnostic per extra field. Field iteration stays in
    // declaration/source order (`compiled_fields` is source order) for
    // deterministic "first conflict wins" attribution.
    //
    // Skipped entirely when a pin is present — see the anchor comment above
    // `pin_subst`. `final_subst` below always prefers `pin_subst`, so this
    // pass would otherwise only double-report the same mismatch the pinned
    // payload-type check reports more precisely on a per-field basis.
    let mut subst: HashMap<String, Type> = HashMap::new();
    let mut conflicted_params: HashSet<String> = HashSet::new();
    if pin_subst.is_none() {
        for (field_name, value) in compiled_fields {
            if let Some(&declared_ty) = declared_by_name.get(field_name.as_str()) {
                if declared_ty.is_error() {
                    continue;
                }
                if let Err(conflict) = unify(declared_ty, &value.result_type, &mut subst)
                    && conflicted_params.insert(conflict.param.clone())
                {
                    let (existing, incoming) = conflict.pair_names();
                    diagnostics.push(
                        Diagnostic::error(format!(
                            "type parameter '{}' bound to both {existing} and {incoming}",
                            conflict.param
                        ))
                        .with_code(DiagnosticCode::EnumTypeArgConflict)
                        .with_label(DiagnosticLabel::new(
                            span,
                            format!(
                                "conflicting type argument for '{}': {existing} vs {incoming}",
                                conflict.param
                            ),
                        )),
                    );
                }
            }
        }
    }
    let final_subst = pin_subst.as_ref().unwrap_or(&subst);

    // Payload-type check: each supplied field that IS declared must carry a
    // value whose compiled type is compatible with the declared field type,
    // AFTER substituting any type parameters bound by inference (or pinned by
    // annotation) above (task γ #4031). Skip Type::Error declared types (an
    // unresolvable declared type already drew a diagnostic in
    // resolve_enum_variant_payloads — anti-cascade); an unknown supplied field
    // is not declared, so it never reaches this check. A substituted type
    // that still carries an unbound type param is conservatively skipped
    // (INV-3) — inference never guesses, so an unmentioned/unpinned param
    // must not spuriously fail this check. When there is NO pin, a field
    // whose declared type MENTIONS a conflicted param (`conflicted_params`
    // above) anywhere within it — a bare `Type::TypeParam(p)` OR a compound
    // type merely nesting one (e.g. `c: List<T>` when sibling fields already
    // conflicted `T`) — is also skipped via `type_mentions_conflicted_param`
    // (amendment: the original skip only matched a bare field, so a compound
    // field mentioning the same conflicted param slipped through and could
    // re-report it a second time). `subst`'s binding for a conflicted param
    // is the arbitrary artifact described in the anchor comment above
    // `pin_subst`, and a pin is exempt from this skip for the same reason
    // given there (a pin's binding is never arbitrary).
    // Non-generic enums are unaffected: no `Type::TypeParam` leaves means
    // `subst` stays empty and `substitute_type_params` is the identity, so
    // this is byte-for-byte the pre-γ check (INV-6).
    //
    // Recursive/applied-field tolerance (task γ #4031 step-8): a CONCRETE
    // substituted type that is enum-shaped (`Type::Enum(n)` or
    // `Type::Applied { name: n, .. }`) is additionally checked against
    // [`enum_types_compatible`], which accepts a supplied `Type::Enum(n)`
    // of the SAME base name. This covers the pinned-recursive case (e.g. a
    // `Tree<Length>`-pinned `Node` field substitutes to concrete
    // `Type::Applied { "Tree", [Length] }`) where the supplied child's
    // erased `result_type` (`Type::Enum("Tree")`, D1/F-Mono erasure — no
    // value ever carries type args) would otherwise spuriously fail raw
    // `type_compatible` (no Applied-vs-Enum rule there). The unpinned case is
    // already handled above by the unbound-type-param skip (the substituted
    // type still carries `TypeParam` and never reaches this call), so this
    // is a confirming belt-and-braces layer for when substitution DOES fully
    // resolve an enum-shaped declared type.
    for (field_name, value) in compiled_fields {
        if let Some(&declared_ty) = declared_by_name.get(field_name.as_str()) {
            if declared_ty.is_error() {
                continue;
            }
            if pin_subst.is_none()
                && !conflicted_params.is_empty()
                && type_mentions_conflicted_param(declared_ty, &conflicted_params)
            {
                continue;
            }
            let substituted = substitute_type_params(declared_ty, final_subst);
            if type_carries_type_param(&substituted) {
                continue;
            }
            if !type_compatible(&substituted, &value.result_type)
                && !enum_types_compatible(
                    &substituted,
                    &value.result_type,
                    enum_defs.all_including_hidden(),
                )
            {
                let (expected, actual) = Type::pair_names(&substituted, &value.result_type);
                diagnostics.push(
                    Diagnostic::error(format!(
                        "field '{field_name}' of variant '{variant_name}' expects type \
                         {expected}, got {actual}"
                    ))
                    .with_code(DiagnosticCode::VariantPayloadType)
                    .with_label(DiagnosticLabel::new(
                        span,
                        format!("expected {expected}, got {actual}"),
                    )),
                );
            }
        }
    }

    // If any field-set/type check above failed for THIS construction, the value
    // cannot be assembled. The variant IS resolved, so the result type is known
    // (`constructed_type`) — return a typed placeholder (not a `Type::Error`
    // poison) so the field-check diagnostics carry the signal without cascading
    // a type mismatch at the binding site.
    if diagnostics.len() > checks_start {
        return CompiledExpr::literal(Value::Undef, constructed_type);
    }

    // Valid construction: order the payload by the variant's DECLARATION order
    // (PRD D6/Q4 — normalize construction-site field order so the value's
    // content-hash / PartialEq / Ord are order-stable). A valid field-set
    // guarantees every declared field is supplied exactly once.
    let ordered: Vec<(&str, &CompiledExpr)> = declared_fields
        .iter()
        .map(|(decl_name, _decl_ty)| {
            let (_, compiled) = compiled_fields
                .iter()
                .find(|(n, _)| n == decl_name)
                .expect("valid field-set guarantees every declared field is supplied");
            (decl_name.as_str(), compiled)
        })
        .collect();
    fold_or_construct(enum_name, variant_name, &ordered, constructed_type)
}

/// An all-literal payload folds to a literal `Value::Enum`; any other payload
/// compiles to the runtime `VariantCtor` node. Only fields that are already
/// `Literal` fold — a negated literal is a `UnOp` and is evaluated at runtime.
fn fold_or_construct(
    enum_name: &str,
    variant_name: &str,
    ordered: &[(&str, &CompiledExpr)],
    constructed_type: Type,
) -> CompiledExpr {
    let literal_payload: Option<Vec<(String, Value)>> = ordered
        .iter()
        .map(|(name, field)| match &field.kind {
            CompiledExprKind::Literal(value) => Some((name.to_string(), value.clone())),
            _ => None,
        })
        .collect();
    match literal_payload {
        Some(payload) => CompiledExpr::literal(
            Value::Enum {
                type_name: enum_name.to_string(),
                variant: variant_name.to_string(),
                payload,
            },
            constructed_type,
        ),
        None => CompiledExpr::variant_ctor(
            enum_name.to_string(),
            variant_name.to_string(),
            ordered
                .iter()
                .map(|(name, field)| (name.to_string(), (*field).clone()))
                .collect(),
            constructed_type,
        ),
    }
}
