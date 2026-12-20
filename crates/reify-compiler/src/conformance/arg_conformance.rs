//! The conformance entry points: ctor args (by type, and by name then type for
//! a connector block), fn-call args, param defaults.

use reify_core::{Diagnostic, DiagnosticCode, DiagnosticLabel, Severity, SourceSpan, Type};
use reify_ir::CompiledExpr;

use crate::builtin_families::is_geometry_function;
use crate::conformance::call_promotion::{
    extract_function_call_name, promote_function_call_to_structure_ref,
};
use crate::conformance::walk_ctx::{
    CTOR_FIELD_CONFORMANCE_SEVERITY, ConformanceRegistries, WalkCtx, diag_at,
};
use crate::conformance::walker::{emit_structure_ref_mismatch, walk_param_against_arg};
use crate::rejected_param_defaults::RejectedParamDefaults;
use crate::types::{TopologyTemplate, ValueCellDecl, ValueCellKind};

/// Verify that a compiled arg value's type conforms to the declared param type
/// in the target structure when the declared type is `Type::TraitObject(trait_name)`
/// or a wrapper thereof (`Type::Option(...)`, `Type::List(...)`, `Type::Set(...)`,
/// `Type::Map(...)`).
///
/// The compiled arg carries the full `CompiledExpr` so the recursive walker can
/// descend into `OptionSome` / `ListLiteral` / `ReflectiveCellList` / `SetLiteral` / `MapLiteral` nodes
/// and derive `arg_call_name` from any nested `FunctionCall` for the existing
/// `Real|Int → StructureRef` promotion.
///
/// Conformance strategy:
/// - `(Type::Option(p), OptionSome(a))` → recurse on inner
/// - `(Type::Option(_), OptionNone)` → OK (none is always valid for Option<T>)
/// - `(Type::List(p), ListLiteral(es) | ReflectiveCellList(es))` → recurse on each element
/// - `(Type::Set(p), SetLiteral(es))` → recurse on each element
/// - `(Type::Map(kp, vp), MapLiteral(entries))` → recurse on each (k, v)
/// - `(Type::TraitObject(req), _)` → leaf check (existing logic)
/// - Wrapped param + unmatched arg kind → fall through (no check)
///
/// Skips silently when:
/// - The target template is not found (external/unknown structure).
/// - The arg name is not found in the target's value cells (positional arg or error).
/// - The declared param type is not a trait object or wrapper thereof.
/// - The compiled_arg has `result_type == Type::Error` (anti-cascade).
///
/// Emits at most one diagnostic per leaf conformance failure.
pub(crate) fn check_trait_arg_conformance(
    target_name: &str,
    arg_name: &str,
    compiled_arg: &CompiledExpr,
    span: SourceSpan,
    registries: ConformanceRegistries<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    // Anti-cascade: if the arg itself had a compilation error, skip.
    if matches!(compiled_arg.result_type, Type::Error) {
        return;
    }

    // Look up the target template — skip if not found (external/forward-ref miss).
    let Some(target) = registries.templates.get(target_name) else {
        return;
    };

    // Find the declared param cell for this arg name.
    let Some(cell) = target
        .value_cells
        .iter()
        .find(|vc| vc.id.member == arg_name)
    else {
        return; // Arg name not found — skip (positional arg or existing error).
    };

    // Recursively walk the param type against the compiled arg.
    // The walker dispatches on (param_type, compiled_arg.kind) pairs for wrappers,
    // and falls through to the leaf helper for Type::TraitObject.
    let mut ctx = WalkCtx {
        arg_name,
        span,
        registries,
        diagnostics,
        // Ctor-conformance entry (value-cell + sub `=` paths): knob-governed
        // (Warning at α). task 5302.
        severity: CTOR_FIELD_CONFORMANCE_SEVERITY,
    };
    walk_param_against_arg(&cell.cell_type, compiled_arg, &mut ctx);
}

/// The full per-argument constructor check, field NAME then field TYPE, for a
/// construction surface whose argument names nothing else validates: today the
/// `connect` connector block, `connect a -> b : T { field = v }`, drained from
/// `PendingBoundCheck::CtorNamedArg`.
///
/// In order:
/// * `target_name` is not in `registries.templates`: return silently. An
///   undefined connector type is reported by `check_sub_structure_existence`.
/// * `arg_name` is not an externally settable member
///   ([`is_settable_ctor_member`]): push [`ctor_unknown_field_error`] and
///   return. There is no `Type::Error` anti-cascade on this half, matching the
///   expression-form binder: a name is decidable without the argument's type.
///   Returning keeps each argument to at most one diagnostic (struct-ctor PRD
///   §6 C2(ii)), even when the name matches a `let` cell that
///   [`check_trait_arg_conformance`]'s any-cell lookup would otherwise
///   type-check.
/// * otherwise: [`check_trait_arg_conformance`], unchanged. A bare
///   trait-typed field IS checked, with no expression-position D6 exemption:
///   a connector is a synthetic sub, and both `sub` forms check it.
pub(crate) fn check_ctor_named_arg(
    target_name: &str,
    arg_name: &str,
    compiled_arg: &CompiledExpr,
    span: SourceSpan,
    registries: ConformanceRegistries<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let Some(template) = registries.templates.get(target_name) else {
        return;
    };
    if !is_settable_ctor_member(template, arg_name) {
        diagnostics.push(ctor_unknown_field_error(arg_name, target_name, span));
        return;
    }
    check_trait_arg_conformance(
        target_name,
        arg_name,
        compiled_arg,
        span,
        registries,
        diagnostics,
    );
}

/// Whether `name` is an externally settable member of `template`: a value cell
/// named `name` whose kind is `Param` or `Auto { .. }` (strict `auto` and
/// `auto(free)` alike, since the match is on the variant, not on `free`).
///
/// This is the WIDE view (a) of the structure-ctor by-name binder in
/// `expr.rs`, and it is wide on purpose. It is used only to SUPPRESS
/// [`ctor_unknown_field_error`], so over-inclusion can only keep that
/// diagnostic silent; it can never make it assert a falsehood. Every ambiguous
/// `Auto` cell is included, so neither `priv param x : T = auto` nor an auto
/// let can produce a false "has no parameter with that name" — the one failure
/// mode an unknown-field diagnostic must never have.
///
/// Callers evaluate it LAZILY, only for a named argument that already failed
/// to bind, rather than materializing a settable-member `Vec`: a hoisted view
/// would allocate on every well-formed ctor call to serve a lookup that almost
/// never happens. The scan is O(cells) against an O(cells) `Vec` build plus an
/// O(cells) `contains`, so the lazy form is never slower even when it fires.
pub(crate) fn is_settable_ctor_member(template: &TopologyTemplate, name: &str) -> bool {
    template.value_cells.iter().any(|vc| {
        vc.id.member == name && matches!(vc.kind, ValueCellKind::Param | ValueCellKind::Auto { .. })
    })
}

/// Build the `E_CTOR_UNKNOWN_FIELD` diagnostic for a named argument `arg_name`
/// that names no externally settable member (see [`is_settable_ctor_member`])
/// of the constructed structure `ctor_name`, labelled at the argument's `span`.
///
/// Severity is [`CTOR_FIELD_CONFORMANCE_SEVERITY`]. One builder serves every
/// construction surface, so the message shape spec §4.9 defines for
/// `CtorUnknownField` lives in one place.
pub(crate) fn ctor_unknown_field_error(
    arg_name: &str,
    ctor_name: &str,
    span: SourceSpan,
) -> Diagnostic {
    diag_at(
        CTOR_FIELD_CONFORMANCE_SEVERITY,
        format!(
            "E_CTOR_UNKNOWN_FIELD: unknown named argument '{}' \
             in call to '{}'; '{}' has no parameter with that name",
            arg_name, ctor_name, ctor_name
        ),
    )
    .with_code(DiagnosticCode::CtorUnknownField)
    .with_label(DiagnosticLabel::new(span, "unknown named argument"))
}

/// Verify that a compiled function-call argument conforms to a declared function
/// parameter type when that type is `Type::TraitObject(trait_name)` or a wrapper
/// thereof (`Type::Option(...)`, `Type::List(...)`, `Type::Set(...)`,
/// `Type::Map(...)`).
///
/// This is the function-call analogue of [`check_trait_arg_conformance`]:
/// whereas that entry point looks the callee up in the structure
/// `template_registry` and reads the param type from a `ValueCellDecl`, this
/// entry point receives the param type directly (from `CompiledFunction.params`)
/// and delegates to the same shared recursive walker `walk_param_against_arg` —
/// inheriting wrapper recursion, StructureRef bound-walking, TraitObject
/// refinement, geometry-trait handling, and Type::Error anti-cascade unchanged.
///
/// The `arg_name` is used as the diagnostic's param label, matching reify's
/// keyword-arg == param-name convention used by the structure path.
///
/// # Anti-cascade
///
/// If `compiled_arg.result_type == Type::Error` the call returns immediately
/// without emitting any diagnostic — the root-cause diagnostic was already
/// emitted by the expression that produced the error.
///
/// See task-4081 design decision §3 for rationale.
pub(crate) fn check_fn_arg_conformance(
    param_type: &Type,
    arg_name: &str,
    compiled_arg: &CompiledExpr,
    span: SourceSpan,
    registries: ConformanceRegistries<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    // Anti-cascade: if the arg itself had a compilation error, skip.
    if matches!(compiled_arg.result_type, Type::Error) {
        return;
    }

    // Recursively walk the param type against the compiled arg.
    let mut ctx = WalkCtx {
        arg_name,
        span,
        registries,
        diagnostics,
        // Fn-call trait-conformance is OUT OF SCOPE for the 5302 ctor knob and
        // must stay a hard error (preserves task-4081 fn-call semantics).
        severity: Severity::Error,
    };
    walk_param_against_arg(param_type, compiled_arg, &mut ctx);
}

/// The value cells subject to param-default conformance: `value_cells` ∪ the
/// members of every port body.
///
/// `TopologyTemplate.value_cells` is NOT the whole surface: port-body params are
/// compiled separately (`entity.rs` port arm) under the composite member name
/// `ValueCellId(entity, "<port>.<param>")` and stored on `CompiledPort.members`,
/// a DISJOINT list that is deliberately never merged into `value_cells`
/// (`reify_ast::decl`'s `collect_param_default_candidates` doc-comment records
/// why: `set_parameter`, the GUI property panel, and
/// `find_param_default_expr`/`find_param_default_span` cell_id resolution all
/// key off `value_cells` and must not see port-internal names).
///
/// Walking only `value_cells` therefore left every port-member param default
/// unchecked at EVERY arm below — a `Geometry`, `String` or `StructureRef`
/// default inside a `port { }` block compiled with zero diagnostics (task 7174).
/// Chaining here rather than adding a second call site keeps ONE loop body, so
/// the two lists cannot drift apart again.
///
/// `CompiledGuardedGroup.members` / `.else_members` is deliberately OUT of this
/// chain. A guarded param already carries its own separately-owned decision
/// about default checking — `guards.rs` omits the sibling `check_param_default_type`
/// at that site on purpose, pinned by
/// `guarded_param_dimension_mismatched_default_does_not_check_param_default_type`
/// — so extending conformance there is a change with its own acceptance
/// criteria, not a ride-along on this one. Mechanically it would be one more
/// `.chain(…)` here; structurally it still needs no second call site.
///
/// UNANNOTATED cells ARE judged here, against the `Type::dimensionless_scalar()`
/// INFERENCE FALLBACK the compiler assigns when a `param` names no type — so
/// `param c = Color.Red` reports `Enum(Color)` vs `Real`, naming a type the
/// source never wrote. That is deliberate, and it is not something the port
/// cells introduce: the walk is site-blind by construction (ONE loop body), and
/// the top-level half has reported the fallback this way since α. The asymmetry
/// worth knowing is against the sibling `check_param_default_type` (`entity.rs`),
/// which IS gated on `param.type_expr.is_some()` at both its call sites and so
/// stays silent on the same source (`untyped_port_member_param_with_enum_default_does_not_error`).
/// The two checks are complementary, not alike-gated: where both would judge an
/// annotated default, a rejection by `check_param_default_type` wins and this
/// pass skips the cell (see [`check_param_default_conformance`]). What holds both
/// SITES to one answer is `port_unannotated_param_default_takes_real_fallback_like_top_level`.
///
/// Whether an inference fallback should be judged AT ALL is a live question, and
/// δ (task #5306) made it a loud one: the flip turned this diagnostic into a
/// hard error on source that named no type. It is recorded here rather than
/// pre-empted because
/// gating it is a behaviour change at BOTH sites — this chain cannot skip the
/// fallback for port cells without also skipping it for top-level ones, which is
/// exactly the parity this task established. The bit such a gate would need
/// (`param.type_expr.is_some()`, already computed at both `check_param_default_type`
/// call sites) is not carried on `ValueCellDecl` today.
fn param_default_cells(template: &TopologyTemplate) -> impl Iterator<Item = &ValueCellDecl> {
    template
        .value_cells
        .iter()
        .chain(template.ports.iter().flat_map(|p| p.members.iter()))
}

/// Check that each `Param`-kind cell enumerated by [`param_default_cells`]
/// (template value cells ∪ port-body members) with a default expression has a
/// default whose type is compatible with the declared `cell_type`, for nominal
/// leaf types (task-4584):
///
/// - **`Type::StructureRef`** params: applies an inline skip-list (see the arm
///   comment below for rationale — concretely, a `StructureRef` default for a
///   `StructureRef` param is intentionally not rejected here because nominal-name
///   mismatch does not imply incompatibility in Reify at eval time) and calls
///   [`emit_structure_ref_mismatch`] directly for clearly incompatible primitive
///   types (String, Int, …).  Does **not** delegate to `walk_param_against_arg`.
///   Skips if `default_expr.result_type` is `Type::Error` (anti-cascade).
///
/// - **`Type::Geometry`** params: uses a geometry-function-aware predicate rather
///   than `type_compatible` — geometry constructors compile to a scalar placeholder
///   (GHR-γ), so plain `type_compatible(Geometry, result_type)` would falsely reject
///   them.  Handled inline by the `Type::Geometry` arm below (no separate helper).
///
/// - **Every other cell type** (Real, Int, String, List, …): the general
///   concrete-leaf arm routes the default through [`walk_param_against_arg`],
///   as described at that arm.
///
/// A cell in `rejected_at_declaration` is skipped: its default was already
/// rejected by the declaration-site `check_param_default_type`, and one mistake
/// gets one diagnostic (PRD D4-4). The skip keys on the cell that check rejected
/// (its identity plus its span), not on the cell type, because trait-injected
/// cells (`checker.rs` `check_phase_inject_defaults`) and unannotated fallback
/// cells reach only this pass and share their cell types with the ones the
/// declaration check judges.
pub(crate) fn check_param_default_conformance(
    template: &TopologyTemplate,
    registries: ConformanceRegistries<'_>,
    rejected_at_declaration: &RejectedParamDefaults,
    diagnostics: &mut Vec<Diagnostic>,
) {
    for vc in param_default_cells(template) {
        if vc.kind != ValueCellKind::Param {
            continue;
        }
        if rejected_at_declaration.contains(vc) {
            continue;
        }
        let Some(default) = &vc.default_expr else {
            continue;
        };
        match &vc.cell_type {
            Type::StructureRef(_) => {
                // Anti-cascade: skip when the default expression itself had a compile error.
                if matches!(default.result_type, Type::Error) {
                    continue;
                }
                // Get the effective type, accounting for FunctionCall→StructureRef promotion
                // (e.g. `Steel_AISI_1045()` may carry a numeric fallback result_type but
                // its callee IS a known structure template → promote to StructureRef).
                let promoted =
                    promote_function_call_to_structure_ref(default, registries.templates);
                let effective_ty = promoted.as_ref().unwrap_or(&default.result_type);
                // Conservatively skip when the effective type is plausibly structure-
                // compatible at the eval level:
                //   • StructureRef(_) — a concrete type used as default for an abstract-like
                //     param (e.g. `Steel_AISI_1045` default for `Material`) is valid in Reify;
                //     nominal-name mismatch here does NOT imply incompatibility.
                //   • TraitObject(_) — may resolve to a conforming struct at evaluation.
                //   • TypeParam(_) — unresolved generic; conformance decided at instantiation.
                //   • Geometry — carries no nominal identity to verify here.
                // Only emit for clearly incompatible primitive types (String, Int, Scalar, …).
                if matches!(
                    effective_ty,
                    Type::StructureRef(_)
                        | Type::TraitObject(_)
                        | Type::TypeParam(_)
                        | Type::Geometry
                ) {
                    continue;
                }
                let mut ctx = WalkCtx {
                    arg_name: vc.id.member.as_str(),
                    span: vc.span,
                    registries,
                    diagnostics,
                    // Param-default conformance is a ctor-conformance entry:
                    // knob-governed (Warning at α). task 5302.
                    severity: CTOR_FIELD_CONFORMANCE_SEVERITY,
                };
                emit_structure_ref_mismatch(&vc.cell_type, effective_ty, &mut ctx);
            }
            Type::Geometry => {
                // Anti-cascade: skip when the default expression itself had an error or
                // is an unresolved type param — both are unverifiable.
                if matches!(default.result_type, Type::Error | Type::TypeParam(_)) {
                    continue;
                }
                // Geometry constructors (box/cylinder/...) compile to a
                // `Type::dimensionless_scalar()` PLACEHOLDER (GHR-γ), so
                // `type_compatible(Geometry, default.result_type)` would FALSELY reject
                // every legitimate geometry default.  Instead we detect geometry by:
                //   1. result_type is already Type::Geometry (a let-bound geometry ref), or
                //   2. the callee is a known geometry function (box/cylinder/sphere/...).
                // This is the same signal `check_leaf_trait_conformance` uses for args.
                let is_geometry_default = matches!(default.result_type, Type::Geometry)
                    || extract_function_call_name(default)
                        .map(is_geometry_function)
                        .unwrap_or(false);
                if !is_geometry_default {
                    // task 5302 α (D8): emit at the ctor-conformance knob severity
                    // (Warning at α), not a hard error — so ALL param-default
                    // diagnostics are governed by the single knob and the δ flip
                    // promotes them uniformly. Previously `Diagnostic::error`.
                    diagnostics.push(
                        diag_at(
                            CTOR_FIELD_CONFORMANCE_SEVERITY,
                            format!(
                                "param '{}' has type 'Geometry' but its default expression has non-geometry type '{}'",
                                vc.id.member, default.result_type
                            ),
                        )
                        .with_code(DiagnosticCode::TypeNotConformingToStructureRef)
                        .with_label(DiagnosticLabel::new(
                            vc.span,
                            format!(
                                "expected a geometry expression, got '{}'",
                                default.result_type
                            ),
                        )),
                    );
                }
            }
            // General concrete-leaf param defaults (task 5302 α, D8): every param
            // type beyond `StructureRef`/`Geometry` — `String`, `Int`, `Real`,
            // `Bool`, `Selector`, `Vector`, `Option<…>`, `List<…>`, `TraitObject`,
            // … — routes its compiled default through the SAME shared walker used
            // by the call-site ctor entries, at the knob severity. This closes the
            // param-default half of the "all concrete field types" generalization:
            // a `param label : String = 42` default now diagnoses identically to a
            // call-site `Widget(label: 42)` (same `ArgTypeMismatch`, same message).
            //
            // The old `_ => continue` silently accepted every non-StructureRef/
            // non-Geometry default (the "future work" hole this task fills). The
            // walker single-sources both the anti-cascade skip list and the
            // param-family gating: its relation, `conformance_accepts`, skips
            // `Error`/`TypeParam`/`Geometry`/`TraitObject` ARG types, and judges
            // a PARAM type only when one of its family arms checks it. So routing here
            // is unconditional but diagnosing is not — a default at an
            // un-vetted family stays silent, and no gating logic is duplicated
            // at this call site. Only the top-level `Error`-default guard is
            // repeated, matching the `StructureRef`/`Geometry` arms above.
            _ => {
                // Anti-cascade: skip when the default expression itself had a
                // compile error (its root-cause diagnostic was already emitted).
                if matches!(default.result_type, Type::Error) {
                    continue;
                }
                let mut ctx = WalkCtx {
                    arg_name: vc.id.member.as_str(),
                    span: vc.span,
                    registries,
                    diagnostics,
                    // Param-default conformance is a ctor-conformance entry:
                    // knob-governed (Warning at α). task 5302.
                    severity: CTOR_FIELD_CONFORMANCE_SEVERITY,
                };
                walk_param_against_arg(&vc.cell_type, default, &mut ctx);
            }
        }
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod ctor_named_arg_tests;
