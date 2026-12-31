//! Pre-step: pre-compute the trait-name and structure-name sets on
//! [`CompilationCtx`] so that both `phase_fn_signatures` and `phase_traits` can
//! consume them without re-deriving the same information twice.
//!
//! ## Why a separate phase?
//!
//! In the original design, `phase_traits` built `trait_names` and
//! `structure_names` as local `HashSet<String>` values for its own use.
//! Because fn-signature resolution runs BEFORE `phase_traits`, it had no
//! access to those sets and passed empty ones, causing any fn parameter
//! or return type that referenced a user-defined structure or trait name to
//! produce a spurious "unresolved type" Error diagnostic.  The argument is
//! unchanged by task 5494's reorder — only the consumer's name is: the
//! signature-resolving phase is now `functions_phase::phase_fn_signatures`,
//! which likewise runs before `phase_traits` and would likewise otherwise
//! pass empty name sets.
//!
//! Lifting the construction into this tiny pre-step (run before
//! `enums_phase::resolve_enum_variant_payloads` +
//! `enums_phase::bind_resolution_enums`, and before
//! `functions_phase::phase_fn_signatures`) stores the result on
//! `CompilationCtx.resolution_trait_names` / `CompilationCtx.resolution_ctors`.
//! Both `phase_fn_signatures` and `phase_traits` then read the cached ctx
//! fields instead of rebuilding or doing without.
//!
//! All inputs required for construction are available before
//! `phase_fn_signatures`:
//! - `ctx.seen_entity_names` — populated by `pre_pass::collect_decl_refs`
//! - `ctx.enum_defs` — populated by `pre_pass::collect_decl_refs`
//! - the `DeclRefs` trait, fn, structure and enum refs — populated by
//!   `pre_pass::collect_decl_refs`
//! - `prelude.trait_defs` / `prelude.templates` / `prelude.enum_defs` /
//!   `prelude.functions` — from the caller's prelude

use std::collections::HashMap;

use crate::compile_builder::ctx::CompilationCtx;
use crate::compile_builder::module_env::{ModuleEnv, OwnDefinitions};
use crate::compile_builder::pre_pass::DeclRefs;
use crate::type_ctor_table::{CtorTypeParams, EnumCtor, TypeCtorTable};
use crate::types::CompiledModule;

/// Pre-compute the trait-name set, the constructor table and the declared-fn-name
/// set and store them on `ctx` for consumption by downstream phases.
///
/// **Must be called** after `aliases_phase::phase_aliases` and **before**
/// `enums_phase::resolve_enum_variant_payloads` (which reads the name sets to
/// resolve variant field types) and `functions_phase::phase_fn_signatures`.
///
/// The trait names and the table's structure names mirror the construction
/// logic previously local to `phase_traits` (lines 71-97 of the original
/// `traits_phase.rs`), so they are semantically identical — they just live on
/// `ctx` instead of a local let. `declared_fn_names` (task #5371) joined them because it has the same
/// shape and the same two consumers, and because it must be complete before the
/// first fn BODY compiles — which deriving it from compiled fn output cannot
/// guarantee.
pub(crate) fn build_resolution_names(
    ctx: &mut CompilationCtx,
    prelude: &[&CompiledModule],
    decl_refs: &DeclRefs<'_>,
) {
    // Trait names: local declarations (from syntax) + every prelude trait def.
    // Collected before compile_trait runs so trait members whose types reference
    // other traits can resolve their siblings. Trait-name resolution is last in
    // precedence (builtins → type params → alias → structure → trait) so
    // existing name-reuse stays backward compatible.
    ctx.resolution_trait_names = decl_refs
        .trait_refs
        .iter()
        .map(|t| t.name.clone())
        .chain(
            prelude
                .iter()
                .flat_map(|m| m.trait_defs.iter().map(|t| t.name.clone())),
        )
        .collect();

    // The constructor table (PRD
    // docs/prds/v0_6/generic-instantiation-and-call-binding.md §5 D2).
    //
    // Structures: local structure, occurrence and purpose-nested structure
    // declarations that define their name first (the names
    // `ctx.local_template_name_iter()` yields), as written, then every prelude
    // module's exported templates (topology templates == structure instances
    // whose names are also valid StructureRef targets), compiled. The first
    // entry for a name wins.
    //
    // Enums: the winners `name_env::bind_visible` offers, the same set
    // `EnumTable::nameable` yields, so a hidden enum (a direct import's non-pub
    // enum) cannot be spelled through the table. A local winner is held as
    // written, a prelude one compiled.
    let structures = decl_refs
        .structure_ctors
        .iter()
        .map(|(name, params)| (name.to_string(), CtorTypeParams::Written(params.to_vec())))
        .chain(prelude.iter().flat_map(|m| {
            m.templates.iter().map(|t| {
                (
                    t.name.clone(),
                    CtorTypeParams::Compiled(t.type_params.clone()),
                )
            })
        }));
    let mut local_enums: HashMap<&str, _> = HashMap::new();
    for (name, params) in &decl_refs.enum_ctors {
        local_enums.entry(*name).or_insert(*params);
    }
    let enum_env = ModuleEnv::of(
        OwnDefinitions::none(&ctx.module).with_enums(&ctx.enum_defs),
        prelude,
    );
    let enums: Vec<EnumCtor> = enum_env
        .enums()
        .visible()
        .winners()
        .map(|e| {
            let type_params = match local_enums.get(e.name.as_str()) {
                Some(written) => CtorTypeParams::Written(written.to_vec()),
                None => CtorTypeParams::Compiled(e.type_params.clone()),
            };
            EnumCtor {
                def: e.def_ref(),
                type_params,
            }
        })
        .collect();
    ctx.resolution_ctors = TypeCtorTable::new(structures, enums);

    // Declared fn names: every local `fn` declaration + every prelude function.
    //
    // Taken from the DECLARATION list, so the set is order-independent and
    // complete before the first body compiles — unlike `ctx.functions`, which
    // the unified pass in `phase_entities` grows in source order, and unlike
    // `ctx.resolution_functions`, which holds signature-only stubs until that
    // pass has finished.
    // `CompilationCtx::declared_fn_names` documents why that distinction is the
    // whole reason the set exists.
    ctx.declared_fn_names = decl_refs
        .fn_refs
        .iter()
        .map(|f| f.name.clone())
        .chain(
            prelude
                .iter()
                .flat_map(|m| m.functions.iter().map(|f| f.name.clone())),
        )
        .collect();
}
