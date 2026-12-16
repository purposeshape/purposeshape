//! Trait conformance of a structure (`check_trait_conformance`), and the submodules judging args.

pub(super) mod checker;
use checker::{
    check_phase_build_available_defaults_map, check_phase_check_members_against_requirements,
    check_phase_collect_trait_bounds, check_phase_inject_defaults,
    check_phase_pre_register_default_types, check_phase_resolve_assoc_fns,
    check_phase_resolve_assoc_types, check_phase_resolve_structure_members,
    collect_structure_assoc_fn_sigs, collect_structure_assoc_type_bindings,
};

mod realization_let_env;

mod shadowed_obligation;
pub(crate) use shadowed_obligation::ObligationProvenance;

pub(super) mod sub_component_validation;

pub(crate) mod walk_ctx;
mod call_promotion;
mod trait_leaf;
mod walker;
pub(crate) mod arg_conformance;
pub(crate) mod joint_bound;

use std::collections::{HashMap, HashSet};

use reify_core::{Diagnostic, Type};

use crate::ambient_defaults::AmbientDefaults;
use crate::entity_def_ref::EntityDefRef;
use crate::scope::CompilationScope;
use crate::type_resolution::TypeAliasRegistry;
use crate::types::{
    CompiledAssocFn, CompiledAssocType, CompiledConstraint, CompiledTrait, DefaultKind,
    RequirementKind, ValueCellDecl,
};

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
    enum_defs: &crate::type_resolution::EnumTable,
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
    // Where a shadowed obligation name comes from, for the one Error
    // `shadowed_obligation` reports in place of a generic mismatch.
    provenance: &ObligationProvenance<'_>,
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
        provenance,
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

#[cfg(test)]
/// Trait-conformance cases go through `check_trait_conformance` (inline .ri via `conform_source`); rationale: docs/prds/v0_6/compiler-declaration-passes.md §2.4 / B10.
mod tests;
