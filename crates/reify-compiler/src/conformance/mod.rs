pub(super) mod checker;
use checker::{
    check_phase_build_available_defaults_map, check_phase_check_members_against_requirements,
    check_phase_collect_trait_bounds, check_phase_inject_defaults,
    check_phase_pre_register_default_types, check_phase_resolve_assoc_fns,
    check_phase_resolve_assoc_types, check_phase_resolve_structure_members,
    collect_structure_assoc_fn_sigs, collect_structure_assoc_type_bindings,
};

mod realization_let_env;

pub(super) mod sub_component_validation;
pub(crate) use sub_component_validation::check_sub_structure_existence;

pub(crate) mod walk_ctx;
mod call_promotion;
pub(crate) mod trait_leaf;
mod walker;
pub(crate) mod arg_conformance;

use std::collections::{HashMap, HashSet};

use reify_core::{Diagnostic, DiagnosticCode, DiagnosticLabel, Severity, SourceSpan, Type};
use reify_ir::{CompiledExpr, CompiledExprKind};

use crate::ambient_defaults::AmbientDefaults;
use crate::conformance::call_promotion::{
    extract_function_call_name, promote_function_call_to_structure_ref,
};
use crate::conformance::walker::{emit_structure_ref_mismatch, walk_param_against_arg};
use crate::conformance::walk_ctx::{
    CTOR_FIELD_CONFORMANCE_SEVERITY, ConformanceRegistries, WalkCtx, diag_at,
};
use crate::entity::{EntityDefRef, satisfies_trait_bound};
use crate::rejected_param_defaults::RejectedParamDefaults;
use crate::scope::CompilationScope;
use crate::type_resolution::TypeAliasRegistry;
use crate::types::{
    CompiledAssocFn, CompiledAssocType, CompiledConstraint, CompiledTrait, DefaultKind,
    RequirementKind, TopologyTemplate, ValueCellDecl, ValueCellKind,
};
use crate::units::is_geometry_function;

#[allow(clippy::too_many_arguments)]
pub(crate) fn check_trait_conformance(
    structure: &EntityDefRef<'_>,
    trait_registry: &HashMap<String, &CompiledTrait>,
    // esc-5525-9: each imported trait's defining-module enum names, by trait
    // name, which that trait's default code may spell.
    trait_home_enums: &HashMap<String, HashSet<String>>,
    structure_names: &HashSet<String>,
    trait_names: &HashSet<String>,
    scope: &mut CompilationScope,
    value_cells: &mut Vec<ValueCellDecl>,
    constraints: &mut Vec<CompiledConstraint>,
    constraint_index: &mut u32,
    enum_defs: &[reify_ir::EnumDef],
    calls: crate::call_table::CallTable<'_>,
    alias_registry: &TypeAliasRegistry,
    // task 4497 (ambient-default-material B): the ambient-default table resolved
    // for this structure's scope. Top-level structures are fed the file-level
    // table and resolve at file scope (DD6 → `purpose = None`).
    ambient: &AmbientDefaults,
    // task 4639: enclosing purpose name for innermost-wins resolution. `None`
    // for top-level structures (file scope); `Some(name)` for structures
    // nested inside a purpose body.
    purpose: Option<&str>,
    diagnostics: &mut Vec<Diagnostic>,
    // task 3939 δ: out-param receiving the resolved assoc-fn table, populated by
    // `check_phase_resolve_assoc_fns` (step-8). entity.rs stores it on the
    // conformer's TopologyTemplate (step-12).
    assoc_fns_out: &mut Vec<CompiledAssocFn>,
    // task 3972: out-param receiving the resolved assoc-type table, populated by
    // `check_phase_resolve_assoc_types`. entity.rs stores it on the conformer's
    // TopologyTemplate.
    assoc_types_out: &mut Vec<CompiledAssocType>,
) {
    // task 3973 ιγ: build the assoc-type scope BEFORE resolving structure
    // members so that `param x : AssocTypeName` annotations resolve correctly
    // in check_phase_resolve_structure_members.  We need:
    //   (a) the structure's own `type X = T` bindings (authoritative diagnostics
    //       — UnresolvedType for a bad RHS, TraitAssocTypeNotBound for unbound
    //       required types — are emitted here once, not duplicated downstream);
    //   (b) trait defaults for names the structure didn't bind;
    //   (c) declared_assoc_names for the anti-cascade poison sentinel.
    // This also moves the collect_structure_assoc_type_bindings call early so it
    // is not called twice (the result is reused below for phase 5).
    let structure_assoc_type_bindings = collect_structure_assoc_type_bindings(
        structure,
        alias_registry,
        structure_names,
        trait_names,
        diagnostics,
    );
    // Build assoc_type_scope = own bindings + trait defaults (own wins).
    let mut assoc_type_scope: HashMap<String, Type> = structure_assoc_type_bindings.clone();
    let mut declared_assoc_names: HashSet<String> = HashSet::new();
    for bound in structure.trait_bounds {
        if let Some(ct) = trait_registry.get(&bound.name) {
            for req in &ct.required_members {
                if matches!(req.kind, RequirementKind::AssocType(_)) {
                    declared_assoc_names.insert(req.name.clone());
                }
            }
            for def in &ct.defaults {
                if let DefaultKind::AssocType(ty) = &def.kind
                    && let Some(n) = &def.name
                {
                    declared_assoc_names.insert(n.clone());
                    assoc_type_scope
                        .entry(n.clone())
                        .or_insert_with(|| ty.clone());
                }
            }
        }
    }

    let (structure_param_members, structure_let_members, structure_constraint_labels) =
        check_phase_resolve_structure_members(
            structure,
            structure_names,
            trait_names,
            enum_defs,
            alias_registry,
            &assoc_type_scope,
            &declared_assoc_names,
            diagnostics,
        );

    // Build a combined name→type view for phases that only need to know whether the
    // structure declares a member by name (conflict-suppression, scope pre-registration,
    // which records the overrides injection skips). Phases that must distinguish param from
    // let members use `structure_param_members` / `structure_let_members` directly (phase 5).
    //
    // If a name appears in both maps (no upstream diagnostic prevents it today),
    // the param entry wins: let-first chain means param entries overwrite let entries.
    let structure_all_members: HashMap<String, Type> = structure_let_members
        .iter()
        .chain(structure_param_members.iter())
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();

    // Derive the structure's own assoc-fn signatures (task 3939 δ) so phase 5
    // can exact-match a provided `fn` override against its trait requirement.
    let structure_fn_sigs =
        collect_structure_assoc_fn_sigs(structure, alias_registry, structure_names, trait_names);

    // (structure_assoc_type_bindings was already collected above — before the
    // check_phase_resolve_structure_members call — so it is in scope for phase 5.)

    let mut ctx = check_phase_collect_trait_bounds(
        structure,
        trait_registry,
        &structure_all_members,
        diagnostics,
    );

    // task 4497: synthesize ambient-default Param entries into `ctx.defaults`
    // for unfilled `Param(StructureRef(T))` requirements, BEFORE the
    // pre-register / available-defaults / inject phases read `ctx.defaults` —
    // so an ambient default rides the trait-default rails exactly like a
    // trait-declared param default (DD2). Top-level structures resolve at file
    // scope (DD6 → `purpose = None`); purpose-nested structures pass
    // `Some(purpose_name)` for innermost-wins resolution (task 4639).
    let ambient_param_defaults = ambient.synthesize_param_defaults(
        &ctx.requirements,
        &ctx.defaults,
        &structure_all_members,
        purpose,
    );
    ctx.defaults.extend(ambient_param_defaults);

    let functions = calls.functions;
    let pre = check_phase_pre_register_default_types(
        &ctx,
        &structure_all_members,
        structure.name,
        scope,
        trait_home_enums,
        enum_defs,
        functions,
        diagnostics,
    );

    let available_defaults = check_phase_build_available_defaults_map(&ctx, &pre);

    check_phase_check_members_against_requirements(
        &ctx,
        structure,
        &structure_param_members,
        &structure_let_members,
        &available_defaults,
        &structure_fn_sigs,
        &structure_assoc_type_bindings,
        diagnostics,
    );

    // task 3941 ζ: conformer member-name set for the assoc-fn body
    // bare-member → `self.member` desugar (PRD §4.4). The structure's own
    // params/lets (`structure_all_members`) plus any param/let the conformer
    // gains purely via trait conformance — a trait requirement or trait default
    // it does not redeclare in its own AST — so a default-only trait param
    // referenced bare in an assoc-fn body still desugars to a `self` field.
    let mut conformer_member_names: HashSet<String> =
        structure_all_members.keys().cloned().collect();
    for req in &ctx.requirements {
        if matches!(
            req.kind,
            RequirementKind::Param(_) | RequirementKind::Let(_)
        ) {
            conformer_member_names.insert(req.name.clone());
        }
    }
    for def in &ctx.defaults {
        if matches!(
            def.kind,
            DefaultKind::Param { .. } | DefaultKind::Let { .. }
        ) && let Some(name) = &def.name
        {
            conformer_member_names.insert(name.clone());
        }
    }

    // task 3939 δ: resolve the override-or-injected-default assoc-fn table.
    // Runs after phase 5 (satisfaction checks) but is independent of default
    // injection — it compiles fn bodies into `assoc_fns_out`, it does not touch
    // value cells / constraints.
    check_phase_resolve_assoc_fns(
        &ctx,
        structure,
        &conformer_member_names,
        trait_home_enums,
        enum_defs,
        calls,
        alias_registry,
        structure_names,
        trait_names,
        &structure_fn_sigs,
        diagnostics,
        assoc_fns_out,
    );

    // task 3972: resolve the override-or-injected-default assoc-type table.
    // Runs after phase 5 (same ordering as assoc-fn resolve). Reuses the
    // structure_assoc_type_bindings map built by collect_structure_assoc_type_bindings
    // (which phase 5 already needed for its satisfaction check).
    check_phase_resolve_assoc_types(&ctx, &structure_assoc_type_bindings, assoc_types_out);

    check_phase_inject_defaults(
        &ctx,
        structure,
        &structure_constraint_labels,
        pre,
        scope,
        value_cells,
        constraints,
        constraint_index,
        trait_home_enums,
        enum_defs,
        functions,
        diagnostics,
    );
}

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

// ── Mechanism DrivingJoint bound check (task 4310 — mechanism γ) ─────────────

/// Resolve the nominal joint-structure type of a compiled argument expression.
///
/// **Path A** — `arg.result_type == Type::StructureRef(name)`: returns the name
/// directly. Covers structure-constructor `Coupling()` (once β lands), typed
/// `let` bindings annotated with a joint type, and any future site where the
/// compiler assigns `StructureRef` to a joint expression.
///
/// **Path B** — `arg` is a `CompiledExprKind::FunctionCall` whose callee is a
/// known joint-constructor builtin: maps the lowercase builtin name to the
/// PascalCase nominal type string.
///   couple / gear / screw / rack_and_pinion → "Coupling"
///   fixed                                   → "Fixed"
///   prismatic / revolute / cylindrical /
///   planar / spherical                      → their PascalCase kind names
///
/// Returns `None` for under-typed args (Real, Int, ValueRef without StructureRef
/// result type) and for unknown function names.  Callers skip the check in this
/// case; the α runtime guard backstops these sites (PRD D2).
fn resolve_joint_nominal_type(arg: &CompiledExpr) -> Option<String> {
    // Path A: result_type carries a nominal structure tag.
    //
    // Two variants (task #4605 ε, PRD §4.1):
    //   StructureRef(name)         — e.g. from prismatic(), revolute(), or a
    //                                 literal Coupling joint in a relate block.
    //   Applied { name, .. }       — e.g. from couple(j, ratio) after the
    //                                 couple→Applied change; phantom args are
    //                                 name-ignored (name-only extraction, PRD §4.1).
    //
    // A let-bound coupling (`let c = couple(j, ratio)`) has result_type
    // Applied{"Coupling",[StructureRef("Prismatic")]}; Path B (FunctionCall
    // name-map) does NOT match a ValueRef, so without this Applied arm the L2
    // E_MECHANISM_NONDRIVING_JOINT for `bind(c, v)` would be silently dropped,
    // regressing mechanism_nondriving_joint_diag_e2e.rs.
    match &arg.result_type {
        Type::StructureRef(name) => return Some(name.clone()),
        Type::Applied { name, .. } => return Some(name.clone()),
        _ => {}
    }
    // Path B: arg is a FunctionCall to a known joint-constructor builtin.
    //
    // DRIFT NOTE: this name→PascalCase mapping must stay in sync with the
    // joint-constructor builtins and JOINT_KINDS in reify-stdlib/src/joints.rs
    // (pub(crate), not directly importable here).  The unit test
    // `l2_joint_constructor_name_mapping_exhaustive` (conformance/mod.rs mod tests)
    // pins every arm; adding a new joint kind requires updating BOTH this match
    // AND that test.
    if let CompiledExprKind::FunctionCall { function, .. } = &arg.kind {
        let type_name = match function.name.as_str() {
            "couple" | "gear" | "screw" | "rack_and_pinion" => "Coupling",
            "fixed" => "Fixed",
            "prismatic" => "Prismatic",
            "revolute" => "Revolute",
            "cylindrical" => "Cylindrical",
            "planar" => "Planar",
            "spherical" => "Spherical",
            _ => return None,
        };
        return Some(type_name.to_owned());
    }
    None
}

/// Walk a `CompiledExpr` tree and emit
/// [`DiagnosticCode::MechanismNonDrivingJoint`] for each eval-builtin
/// mechanism call whose joint argument resolves to a known non-driving joint type.
///
/// ## Covered builtins (task γ step-8)
///
/// | Builtin | Arity condition | Joint arg index |
/// |---------|-----------------|-----------------|
/// | `bind`  | any             | 0               |
/// | `dim`   | any             | 0               |
/// | `sweep` | arity == 4      | 1               |
///
/// The arity-4 guard on `sweep` disambiguates the kinematic
/// `sweep(mechanism, joint, range, steps)` from the geometry
/// `sweep(profile, path)` (arity 2).  The geometry form is not a
/// mechanism builtin and must not be checked.
///
/// ## Joint-type resolution
///
/// Uses [`resolve_joint_nominal_type`]: Path A (`result_type == StructureRef`)
/// first, then Path B (FunctionCall to a known joint-constructor builtin).
/// Under-typed args (Real, Int, etc. with unknown callee) are silently skipped
/// — the α runtime guard backstops those sites (PRD D2).
///
/// ## Trait-bound check
///
/// Looks up the resolved structure name in `template_registry`.  If the
/// structure's `trait_bounds` do NOT satisfy `DrivingJoint` (checked via
/// [`satisfies_trait_bound`], which walks the refinement chain transitively),
/// one `MechanismNonDrivingJoint` diagnostic is emitted naming the type.
///
/// Coupling (trait_bounds = ["Joint"], NOT "DrivingJoint") → rejected.
/// Prismatic/Revolute/etc. (trait_bounds = ["DrivingJoint"]) → accepted.
///
/// Crucially, the check is **gated on Joint conformance**: if the resolved
/// structure does NOT satisfy `Joint` (i.e. it is not a joint type at all,
/// e.g. someone writes `bind(someBox, v)`), the function silently skips it
/// rather than emitting a misleading "joint type 'Box' does not satisfy
/// DrivingJoint" message.  A future generic type-mismatch pass will handle
/// that case.
///
/// ## L1/L2 disjoint invariant (PRD D2, "one code two sites")
///
/// [`DiagnosticCode::MechanismNonDrivingJoint`] has two emission sites:
/// - **L1 (eval):** `detect_nondriving_joint_errors` in `engine_eval.rs`
/// - **L2 (compile):** this function (task γ)
///
/// Double-emission is not a problem in the `reify check` CLI: `cmd_check`
/// (reify-cli/src/main.rs) returns early on any compile-time
/// `Severity::Error` diagnostic **before** invoking `engine.check()` (eval).
/// So: L2 fires → CLI exits → L1 never runs for the same expression.
/// The two sites are complementary (L2 for direct-constructor / nominal-typed
/// args; L1 for dynamically-determined joint values), not cumulative.
///
/// ## Diagnostic span
///
/// Uses the `representative_span` threaded by [`phase_fn_arg_conformance`]
/// from the enclosing field / constraint / realization.
pub(crate) fn check_expr_mechanism_joint_bound(
    expr: &CompiledExpr,
    template_registry: &HashMap<String, &TopologyTemplate>,
    trait_registry: &HashMap<String, &CompiledTrait>,
    span: SourceSpan,
    diagnostics: &mut Vec<Diagnostic>,
) {
    expr.walk(&mut |node: &CompiledExpr| {
        let CompiledExprKind::FunctionCall { function, args } = &node.kind else {
            return;
        };
        // Determine which argument position carries the joint.
        // bind/dim: arg0.  sweep@arity4 (kinematic): arg1.
        // Arity-2 sweep = geometry (CSG) — skip.
        let joint_arg_idx: usize = match function.name.as_str() {
            "bind" | "dim" => 0,
            "sweep" if args.len() == 4 => 1,
            _ => return,
        };
        let Some(joint_arg) = args.get(joint_arg_idx) else {
            return; // Arity too low — skip (malformed / already-diagnosed).
        };
        // Resolve the nominal joint type.
        let Some(type_name) = resolve_joint_nominal_type(joint_arg) else {
            return; // Under-typed / unknown — skip (D2: α runtime backstops).
        };
        // Look up the structure in the template registry.
        let Some(tmpl) = template_registry.get(type_name.as_str()) else {
            return; // Not a known structure in this scope — skip.
        };
        // Gate on Joint conformance: only emit MechanismNonDrivingJoint when the
        // structure actually conforms to Joint.  A non-joint StructureRef (e.g.
        // `bind(someBox, v)`) resolved via Path A would otherwise produce a
        // misleading "joint type 'Box' does not satisfy DrivingJoint" message when
        // Box is not a joint at all.  Skipping here keeps the diagnostic precise:
        // "you passed a Joint that is not a DrivingJoint."  The real type-mismatch
        // error (non-joint arg to bind/dim/sweep) is a separate concern for a
        // future generic type-check pass.
        if !satisfies_trait_bound(&tmpl.trait_bounds, "Joint", trait_registry) {
            return; // Not a Joint at all — skip; type-mismatch diagnostics handle it.
        }
        // Check DrivingJoint conformance (transitive through refinements).
        if !satisfies_trait_bound(&tmpl.trait_bounds, "DrivingJoint", trait_registry) {
            diagnostics.push(
                Diagnostic::error(format!(
                    "joint type '{}' does not satisfy DrivingJoint: \
                     bind/dim/sweep require an independent motion variable; \
                     Coupling (derived motion) and Fixed (0-DOF) cannot be driven",
                    type_name
                ))
                .with_code(DiagnosticCode::MechanismNonDrivingJoint)
                .with_label(DiagnosticLabel::new(
                    span,
                    format!("'{}' is not a DrivingJoint", type_name),
                )),
            );
        }
    });
}

#[cfg(test)]
/// Trait-conformance cases go through `check_trait_conformance` (inline .ri via `conform_source`); rationale: docs/prds/v0_6/compiler-declaration-passes.md §2.4 / B10.
mod tests {
    use super::*;
    use crate::compile_builder::ctx::CompilationCtx;
    use crate::compile_builder::enums_phase::bind_resolution_enums;
    use crate::compile_builder::names_phase::build_resolution_names;
    use crate::compile_builder::pre_pass::collect_decl_refs;
    use crate::compile_builder::traits_phase::phase_traits;

    use reify_core::ContentHash;
    use reify_ir::{CompiledFunction, ResolvedFunction, Value};

    use super::checker::resolve_let_advertised_type;

    /// Everything one `check_trait_conformance` call produced for its conformer.
    ///
    /// `injected_cells` and `injected_constraints` are the call's value-cell and
    /// constraint out-params. They start empty, so they hold ONLY what conformance
    /// injected from trait defaults — never the conformer's own members.
    struct ConformanceRun {
        diagnostics: Vec<Diagnostic>,
        injected_cells: Vec<ValueCellDecl>,
        injected_constraints: Vec<CompiledConstraint>,
        assoc_fns: Vec<CompiledAssocFn>,
    }

    /// Run `check_trait_conformance` for `structure_def` against `traits`.
    ///
    /// The ONE in-test call site of `check_trait_conformance`, so the scaffolding
    /// (scope, out-params, registries, the 16-argument call itself) is written once
    /// and a future signature change is edited once.
    fn conform(
        traits: &[CompiledTrait],
        structure_def: &reify_ast::StructureDef,
        enum_defs: &[reify_ir::EnumDef],
        structure_names: &HashSet<String>,
        trait_names: &HashSet<String>,
    ) -> ConformanceRun {
        let entity_ref = EntityDefRef::from(structure_def);
        let trait_registry: HashMap<String, &CompiledTrait> =
            traits.iter().map(|t| (t.name.clone(), t)).collect();
        let mut scope = CompilationScope::new(&structure_def.name);
        let mut value_cells: Vec<ValueCellDecl> = vec![];
        let mut constraints: Vec<CompiledConstraint> = vec![];
        let mut constraint_index = 0u32;
        let functions: &[CompiledFunction] = &[];
        let alias_registry = TypeAliasRegistry::new();
        let mut diagnostics: Vec<Diagnostic> = vec![];
        let mut assoc_fns: Vec<CompiledAssocFn> = vec![];
        let mut assoc_types: Vec<CompiledAssocType> = vec![];

        check_trait_conformance(
            &entity_ref,
            &trait_registry,
            &HashMap::new(),
            structure_names,
            trait_names,
            &mut scope,
            &mut value_cells,
            &mut constraints,
            &mut constraint_index,
            enum_defs,
            crate::call_table::CallTable::complete(functions),
            &alias_registry,
            // task 4497: empty table — these conformance unit tests exercise
            // trait-default behavior, not ambient injection.
            &AmbientDefaults::default(),
            // task 4639: file scope (no enclosing purpose) for unit tests.
            None,
            &mut diagnostics,
            &mut assoc_fns,
            &mut assoc_types,
        );

        ConformanceRun {
            diagnostics,
            injected_cells: value_cells,
            injected_constraints: constraints,
            assoc_fns,
        }
    }

    /// Parse `source`, run the front of a full compile through `phase_traits`, and run
    /// `check_trait_conformance` for its one conformer.
    ///
    /// The phases are production's own, called in the order a full compile runs them:
    /// `collect_decl_refs`, `build_resolution_names`, `bind_resolution_enums`,
    /// `phase_traits`. So the fixture's enums arrive with their declared variants and type
    /// parameters, its names resolve as they do in a real compile, and its traits compile
    /// exactly as production compiles them. Variant payload fields stay unresolved
    /// (`resolve_enum_variant_payloads` is not run), so keep fixtures to unit variants. The
    /// world is otherwise one module with no prelude: only builtin types such as `Real`
    /// and `Bool` and the fixture's own declarations resolve.
    ///
    /// The conformer is the single `structure def` that declares trait bounds;
    /// `source` must contain exactly one. Diagnostics from compiling the traits come
    /// first, then those from conformance — the same two emitters a full compile
    /// runs, without the duplicates `entity.rs` re-emits, so exact diagnostic counts
    /// stay meaningful.
    ///
    /// Fixture conventions:
    /// - Trait bounds are `+`-separated (`structure def S : A + B {}`); the comma
    ///   form is a parse error.
    /// - A trait sub requirement carries parens (`sub mount = Hole()`); without them
    ///   the member is silently dropped from the trait body.
    fn conform_source(source: &str) -> ConformanceRun {
        conform_source_editing_ast(source, |_| {})
    }

    /// [`conform_source`] for a fixture whose every `constraint`, in the traits and in
    /// the conformer alike, carries `label`.
    ///
    /// The grammar has no constraint-label syntax yet, so the fixture is written
    /// unlabeled and the label is set on the parsed AST before the traits compile.
    fn conform_source_with_labeled_constraints(source: &str, label: &str) -> ConformanceRun {
        conform_source_editing_ast(source, |parsed| {
            for declaration in &mut parsed.declarations {
                let members = match declaration {
                    reify_ast::Declaration::Trait(trait_decl) => &mut trait_decl.members,
                    reify_ast::Declaration::Structure(structure) => &mut structure.members,
                    _ => continue,
                };
                for member in members {
                    if let reify_ast::MemberDecl::Constraint(constraint) = member {
                        constraint.label = Some(label.to_string());
                    }
                }
            }
        })
    }

    /// [`conform_source`] with `edit_ast` applied to the parsed module before its
    /// declarations are scanned: for fixtures the grammar cannot spell.
    fn conform_source_editing_ast(
        source: &str,
        edit_ast: impl FnOnce(&mut reify_ast::ParsedModule),
    ) -> ConformanceRun {
        let mut parsed =
            reify_syntax::parse(source, reify_core::ModulePath::single("conformance_test"));
        assert!(
            parsed.errors.is_empty(),
            "parse errors in conformance fixture: {:?}\n{source}",
            parsed.errors
        );
        edit_ast(&mut parsed);

        let mut ctx = CompilationCtx::new();
        let decl_refs = collect_decl_refs(&mut ctx, &parsed);
        assert!(
            ctx.diagnostics.is_empty(),
            "declaration errors in conformance fixture: {:?}\n{source}",
            ctx.diagnostics
        );
        build_resolution_names(&mut ctx, &[], &decl_refs.trait_refs, &decl_refs.fn_refs);
        bind_resolution_enums(&mut ctx, &[]);
        let trait_names = phase_traits(&mut ctx, &[], &decl_refs.trait_refs);

        let mut conformers = parsed
            .declarations
            .iter()
            .filter_map(|d| match d {
                reify_ast::Declaration::Structure(s) => Some(s),
                _ => None,
            })
            .filter(|s| !s.trait_bounds.is_empty());
        let conformer = conformers
            .next()
            .expect("conformance fixture must declare a structure with trait bounds");
        assert!(
            conformers.next().is_none(),
            "conformance fixture must declare exactly one structure with trait bounds:\n{source}"
        );

        let mut run = conform(
            &ctx.trait_defs,
            conformer,
            &ctx.resolution_enums,
            &ctx.resolution_structure_names,
            &trait_names,
        );
        run.diagnostics.splice(0..0, ctx.diagnostics);
        run
    }

    /// The cells conformance injected for `member`, in injection order.
    fn injected_named<'a>(run: &'a ConformanceRun, member: &str) -> Vec<&'a ValueCellDecl> {
        run.injected_cells
            .iter()
            .filter(|cell| cell.id.member == member)
            .collect()
    }

    /// The one diagnostic `run` emitted; fails if it emitted any other number.
    fn sole_diagnostic(run: &ConformanceRun) -> &Diagnostic {
        assert_eq!(
            run.diagnostics.len(),
            1,
            "expected exactly one diagnostic; got: {:?}",
            run.diagnostics
        );
        &run.diagnostics[0]
    }

    /// Assert that `run` emitted exactly one diagnostic, carrying `code`, whose message
    /// contains every one of `fragments`.
    fn assert_sole_diagnostic(run: &ConformanceRun, code: DiagnosticCode, fragments: &[&str]) {
        let diagnostic = sole_diagnostic(run);
        assert_eq!(
            diagnostic.code,
            Some(code),
            "wrong diagnostic code for: {}",
            diagnostic.message
        );
        for fragment in fragments {
            assert!(
                diagnostic.message.contains(fragment),
                "message should contain {fragment:?}; got: {}",
                diagnostic.message
            );
        }
    }

    // --- B10: how same-name trait defaults collide (PRD
    // docs/prds/v0_6/compiler-declaration-passes.md §6) ---
    //
    // Characterization pins. Each fixes the two sets a restructure of the
    // conformance phases must reproduce: the ADVERTISED set (which defaults can
    // satisfy a `param` requirement) and the INJECTED set (the cells conformance
    // adds to the conformer).
    //
    // Only Param-keyed advertisements are pinned. A Let-keyed one is read solely by a
    // `let` requirement (a trait `let` with no value), which the parser cannot express,
    // so it is unobservable from source and a restructure need not reproduce it.

    /// Pass 1, annotated-`let` loser: `A`'s `param x` claims the scope slot first, so
    /// `B`'s annotated `let x` is not injected, and the Param default is what satisfies
    /// `C`'s `param x` requirement.
    #[test]
    fn annotated_trait_let_losing_to_same_name_param_is_not_injected() {
        let run = conform_source(
            r"
            trait A { param x : Real = 1.0 }
            trait B { let x : Real = 2.0 }
            trait C { param x : Real }
            structure def S : A + B + C {}
            ",
        );

        assert!(
            run.diagnostics.is_empty(),
            "C's `param x` must be satisfied by A's Param default; got: {:?}",
            run.diagnostics
        );
        let injected = injected_named(&run, "x");
        assert_eq!(
            injected.len(),
            1,
            "exactly one cell named `x` must be injected; got: {:?}",
            run.injected_cells
        );
        assert_eq!(injected[0].kind, ValueCellKind::Param);
        assert_eq!(injected[0].cell_type, Type::dimensionless_scalar());
        assert!(
            run.injected_constraints.is_empty(),
            "no trait declares a constraint; got: {:?}",
            run.injected_constraints
        );
    }

    /// Pass 1, `param` loser: `B`'s annotated `let x` is bound before `A`'s `param x`,
    /// so the Let wins the slot. The Param is then neither injected nor advertised,
    /// which leaves `C`'s `param x` requirement unsatisfied.
    #[test]
    fn param_losing_to_same_name_annotated_trait_let_is_neither_injected_nor_advertised() {
        let run = conform_source(
            r"
            trait A { param x : Real = 1.0 }
            trait B { let x : Real = 2.0 }
            trait C { param x : Real }
            structure def S : B + A + C {}
            ",
        );

        assert_sole_diagnostic(&run, DiagnosticCode::MissingRequiredMember, &["'x'"]);
        let injected = injected_named(&run, "x");
        assert_eq!(
            injected.len(),
            1,
            "exactly one cell named `x` must be injected; got: {:?}",
            run.injected_cells
        );
        assert_eq!(injected[0].kind, ValueCellKind::Let);
        assert!(
            run.injected_constraints.is_empty(),
            "no trait declares a constraint; got: {:?}",
            run.injected_constraints
        );

        let control = conform_source(
            r"
            trait A { param x : Real = 1.0 }
            trait C { param x : Real }
            structure def S : A + C {}
            ",
        );
        assert!(
            control.diagnostics.is_empty(),
            "without the Let trait, A's default alone must satisfy C; got: {:?}",
            control.diagnostics
        );
    }

    /// Pass 2, unannotated-`let` loser whose slot was claimed in Pass 1: `A`'s
    /// `param x` owns the scope slot, so `B`'s unannotated `let x` is dropped without
    /// being injected, and without being reported as phase drift. Bound order must not
    /// matter, because Pass 1 runs over every default before Pass 2 does. The Bool `let`
    /// makes a wrongly injected Let visibly distinct from the Real `param`.
    #[test]
    fn unannotated_trait_let_losing_to_same_name_param_is_not_injected() {
        let traits = r"
            trait A { param x : Real = 1.0 }
            trait B { let x = true }
        ";
        for bounds in ["A + B", "B + A"] {
            let run = conform_source(&format!("{traits} structure def S : {bounds} {{}}"));

            assert!(
                run.diagnostics.is_empty(),
                "`S : {bounds}`: expected no diagnostics; got: {:?}",
                run.diagnostics
            );
            let injected = injected_named(&run, "x");
            assert_eq!(
                injected.len(),
                1,
                "`S : {bounds}`: exactly one cell named `x` must be injected; got: {:?}",
                run.injected_cells
            );
            assert_eq!(injected[0].kind, ValueCellKind::Param, "`S : {bounds}`");
        }
    }

    /// Pass 2, unannotated-`let` loser whose name the conformer itself declares: `S`'s
    /// own `param x` overrides `B`'s unannotated `let x`, so conformance injects nothing
    /// for it. The `param` uses Bool, the let's inferred type, so the conformer-collision
    /// rule has nothing to object to.
    #[test]
    fn structure_member_overriding_unannotated_trait_let_injects_nothing() {
        let run = conform_source(
            r"
            trait B { let x = true }
            structure def S : B { param x : Bool = true }
            ",
        );

        assert!(
            run.diagnostics.is_empty(),
            "expected no diagnostics; got: {:?}",
            run.diagnostics
        );
        assert!(
            injected_named(&run, "x").is_empty(),
            "the conformer's own `x` must win; got injected: {:?}",
            run.injected_cells
        );
    }

    /// Pins a known defect, #9410: a trait default the conformer overrides is still
    /// advertised, so `A`'s `param x` default falsely satisfies `C`'s `param x` requirement
    /// although `S`'s own `let x` replaces it and `S` has no `param x`. The fix flips the
    /// first assertion to the missing-member diagnostic of the control without `A`,
    /// `let_member_does_not_satisfy_param_requirement`.
    #[test]
    fn overridden_trait_param_default_falsely_satisfies_param_requirement() {
        let run = conform_source(
            r"
            trait A { param x : Real = 1.0 }
            trait C { param x : Real }
            structure def S : A + C { let x : Real = 2.0 }
            ",
        );

        assert!(
            run.diagnostics.is_empty(),
            "current behaviour (#9410): A's overridden default still satisfies C's \
             `param x`, so nothing is reported; got: {:?}",
            run.diagnostics
        );
        assert!(
            injected_named(&run, "x").is_empty(),
            "the conformer declares `x`, so nothing is injected for it; got: {:?}",
            run.injected_cells
        );
    }

    /// Pass 2, compile error: `let a = b` fails on the unresolved `b`. The root cause is
    /// reported exactly once and `a` is not injected. `a` is also poisoned in scope, so
    /// the dependent `let c = a` compiles silently against the poison instead of
    /// cascading into a second "unresolved name" — which is how `c` still gets injected.
    #[test]
    fn trait_let_with_compile_error_reports_root_cause_once_and_is_not_injected() {
        let run = conform_source(
            r"
            trait T {
                let a = b
                let c = a
            }
            structure def S : T {}
            ",
        );

        let errors: Vec<_> = run
            .diagnostics
            .iter()
            .filter(|d| d.severity == Severity::Error)
            .collect();
        assert_eq!(
            errors.len(),
            1,
            "expected only the root-cause error, with no cascade for `c`; got: {:?}",
            run.diagnostics
        );
        assert_eq!(errors[0].code, Some(DiagnosticCode::UnresolvedName));
        assert!(
            errors[0].message.contains("unresolved name: b"),
            "the root cause is the unresolved `b`; got: {}",
            errors[0].message
        );
        assert!(
            injected_named(&run, "a").is_empty(),
            "`a` failed to compile and must not be injected; got: {:?}",
            run.injected_cells
        );
        let injected_c = injected_named(&run, "c");
        assert_eq!(
            injected_c.len(),
            1,
            "`c` compiles against the poisoned `a` and is injected once; got: {:?}",
            run.injected_cells
        );
        assert_eq!(injected_c[0].kind, ValueCellKind::Let);
    }

    // --- Requirement checks and member annotations: what a conformer must provide,
    // and how its own annotations resolve (inline `.ri` through `conform_source`;
    // each asserts the EXACT diagnostic count, which the narrow harness keeps
    // meaningful) ---

    /// A `param` requirement that neither the structure nor any trait default provides
    /// is reported as a missing member.
    #[test]
    fn param_requirement_without_member_or_default_reports_missing_member() {
        let run = conform_source(
            r"
            trait T { param w : Real }
            structure def S : T {}
            ",
        );

        assert_sole_diagnostic(&run, DiagnosticCode::MissingRequiredMember, &["'w'"]);
    }

    /// A `let` member is a computed slot, not a settable one, so it cannot satisfy a
    /// `param` requirement. The diagnostic names the `param` slot the structure must
    /// provide; the properly provided `width` produces nothing.
    #[test]
    fn let_member_does_not_satisfy_param_requirement() {
        let run = conform_source(
            r"
            trait T {
                param width : Real
                param length : Real
            }
            structure def S : T {
                param width : Real
                let length : Real = 2.0
            }
            ",
        );

        assert_sole_diagnostic(
            &run,
            DiagnosticCode::MissingRequiredMember,
            &["'length'", "`param` slot"],
        );
    }

    /// A structure member whose type does not convert to the required type is a type
    /// mismatch, however the trait chain's defaults look.
    #[test]
    fn param_member_of_wrong_type_reports_type_mismatch() {
        let run = conform_source(
            r"
            trait T { param w : Real }
            structure def S : T { param w : Bool }
            ",
        );

        assert_sole_diagnostic(&run, DiagnosticCode::TypeMismatchForTraitMember, &["'w'"]);
    }

    /// With no member of its own, a `param` requirement can still be met by another
    /// trait's default — but only when that default's type fits. A Bool default does
    /// not satisfy a Real requirement.
    #[test]
    fn param_requirement_met_only_by_wrong_typed_default_reports_mismatch() {
        let run = conform_source(
            r"
            trait A { param w : Real }
            trait B { param w : Bool = true }
            structure def S : A + B {}
            ",
        );

        assert_sole_diagnostic(
            &run,
            DiagnosticCode::TypeMismatchForTraitMember,
            &["available default", "'w'"],
        );
    }

    /// A `sub` requirement the structure does not declare is reported by name.
    #[test]
    fn missing_required_sub_component_is_reported() {
        let run = conform_source(
            r"
            structure def Hole {}
            trait T { sub mount = Hole() }
            structure def S : T {}
            ",
        );

        assert_sole_diagnostic(
            &run,
            DiagnosticCode::MissingRequiredSubComponent,
            &["'mount'"],
        );
    }

    /// An enum-typed `param` requirement is satisfied by a structure `param` of the same
    /// enum type: the member's annotation resolves through the enum table.
    #[test]
    fn enum_typed_param_requirement_is_satisfied_by_enum_typed_member() {
        let run = conform_source(
            r"
            enum Polarity { In, Out }
            trait T { param dir : Polarity }
            structure def S : T { param dir : Polarity }
            ",
        );

        assert!(
            run.diagnostics.is_empty(),
            "expected no diagnostics; got: {:?}",
            run.diagnostics
        );
    }

    /// A conformer `param` that gives a non-generic enum type arguments
    /// (`Polarity<Real>`) is a user-facing error, reported once. It is a diagnostic
    /// rather than a `debug_assert!`, so release builds surface it too.
    #[test]
    fn enum_with_type_args_emits_error_diagnostic() {
        let run = conform_source(
            r"
            enum Polarity { In, Out }
            trait T {}
            structure def S : T { param dir : Polarity<Real> }
            ",
        );

        // No diagnostic code identifies this error, so its message does.
        let diagnostic = sole_diagnostic(&run);
        assert!(
            diagnostic
                .message
                .contains("enum `Polarity` does not accept type arguments"),
            "wrong diagnostic: {}",
            diagnostic.message
        );
    }

    /// An unknown type name given type arguments (`NotAnEnum<Real>`) is one unresolved
    /// type, even with an enum declared. It neither resolves silently nor draws the
    /// enum-only "does not accept type arguments" error, which needs the name to be a
    /// declared enum.
    #[test]
    fn unknown_named_type_with_type_args_produces_unresolved_diagnostic() {
        let run = conform_source(
            r"
            enum Polarity { In, Out }
            trait T {}
            structure def S : T { param p : NotAnEnum<Real> }
            ",
        );

        assert_sole_diagnostic(&run, DiagnosticCode::UnresolvedType, &["NotAnEnum"]);
    }

    // --- Default injection: what conformance adds to the conformer ---

    /// A trait's `param` default and its unlabeled constraint, which the conformer does
    /// not override, are both injected: one Param cell carrying the default expression,
    /// and one constraint compiled against that cell.
    #[test]
    fn non_overridden_param_default_and_constraint_are_injected() {
        let run = conform_source(
            r"
            trait T {
                param x : Real = 1.0
                constraint x > 0.0
            }
            structure def S : T {}
            ",
        );

        assert!(
            run.diagnostics.is_empty(),
            "expected no diagnostics; got: {:?}",
            run.diagnostics
        );
        assert_eq!(
            run.injected_cells.len(),
            1,
            "expected exactly the `x` cell; got: {:?}",
            run.injected_cells
        );
        let x = &run.injected_cells[0];
        assert_eq!(x.id.member, "x");
        assert_eq!(x.kind, ValueCellKind::Param);
        assert_eq!(x.cell_type, Type::dimensionless_scalar());
        assert!(
            x.default_expr.is_some(),
            "the trait's default expression must travel with the injected cell"
        );
        assert_eq!(
            run.injected_constraints.len(),
            1,
            "the unlabeled constraint default must be injected; got: {:?}",
            run.injected_constraints
        );
    }

    /// A conformer constraint with the same label as a trait's constraint default
    /// replaces it: the trait's is not injected. The control is
    /// [`labeled_trait_constraint_default_is_injected_when_the_conformer_lacks_that_label`].
    #[test]
    fn conformer_constraint_with_the_trait_constraints_label_suppresses_the_default() {
        let run = conform_source_with_labeled_constraints(
            r"
            trait T {
                param x : Real = 1.0
                constraint x > 0.0
            }
            structure def S : T { constraint x > 1.0 }
            ",
            "pos",
        );

        assert!(
            run.diagnostics.is_empty(),
            "expected no diagnostics; got: {:?}",
            run.diagnostics
        );
        assert!(
            run.injected_constraints.is_empty(),
            "the conformer's own `pos` constraint must stand in for the trait's; got: {:?}",
            run.injected_constraints
        );
    }

    /// A trait's labeled constraint default is injected, label intact, when the
    /// conformer declares no constraint with that label.
    #[test]
    fn labeled_trait_constraint_default_is_injected_when_the_conformer_lacks_that_label() {
        let run = conform_source_with_labeled_constraints(
            r"
            trait T {
                param x : Real = 1.0
                constraint x > 0.0
            }
            structure def S : T {}
            ",
            "pos",
        );

        assert!(
            run.diagnostics.is_empty(),
            "expected no diagnostics; got: {:?}",
            run.diagnostics
        );
        assert_eq!(
            run.injected_constraints.len(),
            1,
            "the labeled constraint default must be injected; got: {:?}",
            run.injected_constraints
        );
        assert_eq!(run.injected_constraints[0].label.as_deref(), Some("pos"));
    }

    /// A trait `param` whose default names an enum variant is injected as an enum-typed
    /// Param cell: the fixture's declared variants reach the compile of the default.
    #[test]
    fn enum_variant_param_default_is_injected_as_enum_typed_param() {
        let run = conform_source(
            r"
            enum Polarity { In, Out }
            trait T { param dir : Polarity = Polarity.In }
            structure def S : T {}
            ",
        );

        assert!(
            run.diagnostics.is_empty(),
            "expected no diagnostics; got: {:?}",
            run.diagnostics
        );
        let dir = injected_named(&run, "dir");
        assert_eq!(dir.len(), 1, "got: {:?}", run.injected_cells);
        assert_eq!(dir[0].kind, ValueCellKind::Param);
        assert_eq!(dir[0].cell_type, Type::Enum("Polarity".to_string()));
        assert!(
            dir[0].default_expr.is_some(),
            "the variant default must travel with the injected cell"
        );
    }

    /// An unannotated trait `let` is compiled against every annotated default, wherever
    /// it is declared: `positive` reads `w` before `w` is declared, and still resolves.
    /// Its injected cell carries the type inferred from the expression (Bool), not the
    /// dimensionless-scalar fallback.
    #[test]
    fn unannotated_trait_let_sees_annotated_defaults_and_is_injected_with_inferred_type() {
        let run = conform_source(
            r"
            trait T {
                let positive = w > 0.0
                param w : Real = 1.0
            }
            structure def S : T {}
            ",
        );

        assert!(
            run.diagnostics.is_empty(),
            "expected no diagnostics; got: {:?}",
            run.diagnostics
        );
        let w = injected_named(&run, "w");
        assert_eq!(w.len(), 1, "got: {:?}", run.injected_cells);
        assert_eq!(w[0].kind, ValueCellKind::Param);
        assert_eq!(w[0].cell_type, Type::dimensionless_scalar());
        let positive = injected_named(&run, "positive");
        assert_eq!(positive.len(), 1, "got: {:?}", run.injected_cells);
        assert_eq!(positive[0].kind, ValueCellKind::Let);
        assert_eq!(
            positive[0].cell_type,
            Type::Bool,
            "the injected let's type is inferred from `w > 0.0`"
        );
    }

    /// An unannotated trait `let` whose expression compiles with only a warning is
    /// still a success: the warning is reported, the cell is injected, and its type is
    /// the one the warning says it defaulted to. An empty list literal warns "cannot
    /// infer element type ... defaulting to Real".
    #[test]
    fn unannotated_trait_let_with_warning_only_compile_is_injected() {
        let run = conform_source(
            r"
            trait T { let xs = [] }
            structure def S : T {}
            ",
        );

        assert!(
            run.diagnostics
                .iter()
                .all(|d| d.severity != Severity::Error),
            "a warning-only compile must not be treated as a failure; got: {:?}",
            run.diagnostics
        );
        assert!(
            run.diagnostics
                .iter()
                .any(|d| d.severity == Severity::Warning),
            "the empty list literal must still warn; got: {:?}",
            run.diagnostics
        );
        let xs = injected_named(&run, "xs");
        assert_eq!(xs.len(), 1, "got: {:?}", run.injected_cells);
        assert_eq!(xs[0].kind, ValueCellKind::Let);
        assert_eq!(
            xs[0].cell_type,
            Type::List(Box::new(Type::dimensionless_scalar()))
        );
    }

    // --- assoc fns (task 3939 δ): requirement matching and the dispatch table ---

    /// A required associated function that the conforming structure does not
    /// provide must surface an `E_TRAIT_FN_NOT_SATISFIED`
    /// (`DiagnosticCode::TraitFnNotSatisfied`) diagnostic naming the declaring
    /// trait and the missing fn.
    #[test]
    fn required_assoc_fn_not_provided_emits_trait_fn_not_satisfied() {
        let run = conform_source(
            r"
            trait Shape { fn req(self) -> Real }
            structure def S : Shape {}
            ",
        );

        assert_sole_diagnostic(&run, DiagnosticCode::TraitFnNotSatisfied, &["Shape", "req"]);
    }

    /// A provided assoc fn whose RETURN TYPE differs from the trait requirement
    /// must surface `TraitFnSignatureMismatch` (§8.8 same-name-different-type)
    /// and must NOT also surface `TraitFnNotSatisfied` — the fn IS present, it
    /// is just mis-typed.
    #[test]
    fn provided_assoc_fn_with_wrong_return_type_emits_signature_mismatch() {
        let run = conform_source(
            r"
            trait Shape { fn area(self) -> Real }
            structure def S : Shape { fn area(self) -> Length { 5mm } }
            ",
        );

        assert_sole_diagnostic(&run, DiagnosticCode::TraitFnSignatureMismatch, &["area"]);
    }

    /// A provided assoc fn with the wrong ARITY (an extra non-self param) is also
    /// a signature mismatch. Same assertions as the return-type case.
    #[test]
    fn provided_assoc_fn_with_wrong_arity_emits_signature_mismatch() {
        let run = conform_source(
            r"
            trait Shape { fn area(self) -> Real }
            structure def S : Shape { fn area(self, extra : Real) -> Real { 0.0 } }
            ",
        );

        assert_sole_diagnostic(&run, DiagnosticCode::TraitFnSignatureMismatch, &["area"]);
    }

    /// A trait's default-providing assoc fn is injected into the conformer's
    /// assoc-fn table when the structure does NOT override it —
    /// `is_override == false`, keyed by `(trait, fn)`.
    #[test]
    fn default_assoc_fn_injected_into_table_when_not_overridden() {
        let run = conform_source(
            r"
            trait Shape { fn area(self) -> Real { 1.0 } }
            structure def S : Shape {}
            ",
        );

        // A default-providing fn imposes no requirement, so conformance is clean.
        assert!(
            run.diagnostics.is_empty(),
            "a default-providing assoc fn should conform cleanly; got: {:?}",
            run.diagnostics
        );
        assert_eq!(
            run.assoc_fns.len(),
            1,
            "expected exactly one injected assoc-fn table entry; got: {:?}",
            run.assoc_fns
        );
        let entry = &run.assoc_fns[0];
        assert_eq!(
            entry.trait_name, "Shape",
            "entry should be keyed by the declaring trait"
        );
        assert_eq!(
            entry.fn_name, "area",
            "entry should be keyed by the fn name"
        );
        assert!(
            !entry.is_override,
            "a non-overridden default must have is_override == false; got: {:?}",
            entry
        );
        assert_eq!(entry.function.name, "area");
        assert_eq!(
            entry.function.return_type,
            Type::dimensionless_scalar(),
            "the injected default's compiled return type should be Real"
        );
    }

    /// When the structure overrides a trait's default-providing assoc fn, the
    /// table entry is the OVERRIDE (`is_override == true`) and its compiled
    /// `function.content_hash` differs from the injected-default's (distinct
    /// body ⇒ distinct hash).
    #[test]
    fn override_assoc_fn_beats_default_in_table() {
        // Reference run: no override → the injected default body (1.0).
        let default_run = conform_source(
            r"
            trait Shape { fn area(self) -> Real { 1.0 } }
            structure def S : Shape {}
            ",
        );
        assert_eq!(
            default_run.assoc_fns.len(),
            1,
            "default run should populate one entry"
        );
        assert!(!default_run.assoc_fns[0].is_override);

        // Override run: structure provides `fn area(self) -> Real { 2.0 }`.
        let override_run = conform_source(
            r"
            trait Shape { fn area(self) -> Real { 1.0 } }
            structure def S : Shape { fn area(self) -> Real { 2.0 } }
            ",
        );
        assert_eq!(
            override_run.assoc_fns.len(),
            1,
            "override run should populate one entry"
        );
        let entry = &override_run.assoc_fns[0];
        assert_eq!(entry.trait_name, "Shape");
        assert_eq!(entry.fn_name, "area");
        assert!(
            entry.is_override,
            "a structure-provided body must set is_override == true; got: {:?}",
            entry
        );

        // override-beats-default: distinct body (2.0 vs 1.0) ⇒ distinct hash.
        assert_ne!(
            entry.function.content_hash, default_run.assoc_fns[0].function.content_hash,
            "the override body (2.0) must compile to a different content hash than \
             the injected default body (1.0)"
        );
    }

    /// An override of a default-providing assoc fn with a mismatched signature
    /// emits `TraitFnSignatureMismatch` and stays out of the dispatch table.
    #[test]
    fn override_of_default_assoc_fn_with_wrong_signature_emits_mismatch_and_skips_table() {
        let run = conform_source(
            r"
            trait Shape { fn area(self) -> Real { 1.0 } }
            structure def S : Shape { fn area(self) -> Length { 5mm } }
            ",
        );

        assert_sole_diagnostic(&run, DiagnosticCode::TraitFnSignatureMismatch, &["area"]);
        assert!(
            run.assoc_fns.is_empty(),
            "a signature-mismatched default override must be kept out of the \
             assoc-fn table; got: {:?}",
            run.assoc_fns
        );
    }

    /// A required-fn override with an unresolvable return annotation reports only
    /// the `UnresolvedType` root cause — no `TraitFnNotSatisfied` and no cascaded
    /// `TraitFnSignatureMismatch` — and stays out of the dispatch table.
    #[test]
    fn required_assoc_fn_override_with_unresolved_annotation_yields_single_diagnostic() {
        let run = conform_source(
            r"
            trait Shape { fn area(self) -> Real }
            structure def S : Shape { fn area(self) -> Nonexistent { 0.0 } }
            ",
        );

        assert_sole_diagnostic(&run, DiagnosticCode::UnresolvedType, &["Nonexistent"]);
        assert!(
            run.assoc_fns.is_empty(),
            "an errored / sig-mismatched required override must be kept out of the \
             assoc-fn table; got: {:?}",
            run.assoc_fns
        );
    }

    // ── unit tests for the resolve_let_advertised_type helper (task 1914) ──

    /// Pins the annotation-wins branch of `resolve_let_advertised_type`.
    ///
    /// When a cell_type annotation is present, the helper must return it unchanged
    /// regardless of what the inferred expression type is. This matches the behavior
    /// at the advertisement site (site 1) where annotated Let defaults bypass the
    /// inferred cache entirely.
    #[test]
    fn resolve_let_advertised_type_prefers_annotation_over_inferred() {
        let inferred = CompiledExpr::literal(Value::Real(0.0), Type::dimensionless_scalar());
        let result = resolve_let_advertised_type(&Some(Type::length()), Some(&inferred));
        assert_eq!(
            result,
            Type::length(),
            "Expected annotation type (Length) to win over inferred type (Real)"
        );
    }

    /// Pins the inferred-fallback branch of `resolve_let_advertised_type`.
    ///
    /// When there is no cell_type annotation but an inferred CompiledExpr is available,
    /// the helper must return the inferred expression's result_type. This is the common
    /// path for unannotated let defaults that passed Pass 2 compilation successfully.
    /// After task 1914 suggestion #1, this is the only non-defensive path for
    /// unannotated lets: a let recorded as `DefaultDisposition::CompileError` never reaches
    /// this helper.
    #[test]
    fn resolve_let_advertised_type_uses_inferred_when_no_annotation() {
        let inferred = CompiledExpr::literal(Value::Real(0.0), Type::dimensionless_scalar());
        let result = resolve_let_advertised_type(&None, Some(&inferred));
        assert_eq!(
            result,
            Type::dimensionless_scalar(),
            "Expected inferred type (Real) when no annotation is present"
        );
    }

    /// Pins the anti-cascade-poison fallback branch of `resolve_let_advertised_type`.
    ///
    /// When neither a cell_type annotation nor an inferred expression is available,
    /// the helper returns `Type::Error` (anti-cascade poison). This arm should not be
    /// reached in practice: at the advertisement call site (site 1) it means phase drift,
    /// which injection reports. The `Type::Error` fallback is defense in depth for release
    /// builds, where that report's `debug_assert!` is a no-op (task 3749, tightening of the
    /// 3639 G-allow carve-out).
    #[test]
    fn resolve_let_advertised_type_falls_back_to_error_when_neither_annotation_nor_inferred() {
        let result = resolve_let_advertised_type(&None, None);
        assert_eq!(
            result,
            Type::Error,
            "Expected Type::Error anti-cascade poison when no annotation and no inferred expression"
        );
    }

    // ── Drift-guard: L2 joint-constructor name → PascalCase type mapping ──────

    /// Pin every arm of [`resolve_joint_nominal_type`]'s Path-B match so that
    /// adding a new joint kind to `reify-stdlib` forces an update here (and in
    /// the match itself).
    ///
    /// **Why this lives here (not in `tests/*.rs`):**
    /// `resolve_joint_nominal_type` is `fn` (private) — only accessible from
    /// `use super::*` inside this `mod tests` block.
    ///
    /// **DRIFT NOTE:** the canonical list of joint constructor builtins and their
    /// runtime `kind` strings lives in `reify-stdlib/src/joints.rs`
    /// (`JOINT_KINDS`, `pub(crate)`) — not directly importable from
    /// `reify-compiler`.  This behavioral test substitutes for a structural
    /// assertion against `JOINT_KINDS`.  A future kind addition requires updates
    /// in BOTH the Path-B match in `resolve_joint_nominal_type` AND this test.
    #[test]
    fn l2_joint_constructor_name_mapping_exhaustive() {
        // Build a minimal FunctionCall CompiledExpr for a given constructor name.
        // result_type = Type::dimensionless_scalar() (arbitrary — Path B ignores it and keeys on
        // the function.name string).
        let make_call = |name: &str| -> CompiledExpr {
            CompiledExpr {
                kind: CompiledExprKind::FunctionCall {
                    function: ResolvedFunction {
                        name: name.to_owned(),
                        qualified_name: format!("std::kinematic::{name}"),
                    },
                    args: vec![],
                },
                result_type: Type::dimensionless_scalar(),
                content_hash: ContentHash(0),
            }
        };

        // ── Non-driving coupling constructors → "Coupling" ────────────────────
        for ctor in ["couple", "gear", "screw", "rack_and_pinion"] {
            assert_eq!(
                resolve_joint_nominal_type(&make_call(ctor)).as_deref(),
                Some("Coupling"),
                "constructor '{ctor}' must resolve to 'Coupling'"
            );
        }

        // ── Non-driving fixed constructor → "Fixed" ───────────────────────────
        assert_eq!(
            resolve_joint_nominal_type(&make_call("fixed")).as_deref(),
            Some("Fixed"),
            "constructor 'fixed' must resolve to 'Fixed'"
        );

        // ── Driving joint constructors → their PascalCase kind names ──────────
        let driving = [
            ("prismatic", "Prismatic"),
            ("revolute", "Revolute"),
            ("cylindrical", "Cylindrical"),
            ("planar", "Planar"),
            ("spherical", "Spherical"),
        ];
        for (ctor, expected) in driving {
            assert_eq!(
                resolve_joint_nominal_type(&make_call(ctor)).as_deref(),
                Some(expected),
                "constructor '{ctor}' must resolve to '{expected}'"
            );
        }

        // ── Unknown constructor → None (skip, no diagnostic) ─────────────────
        assert_eq!(
            resolve_joint_nominal_type(&make_call("unknown_joint")).as_deref(),
            None,
            "unknown constructor must return None (not a recognized joint builtin)"
        );
    }
}
