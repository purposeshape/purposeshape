//! A module's resolver of the type a `let` is written with, resolved as
//! `compile_entity` resolves a let annotation: over the module's resolution
//! context, with its enums the enum fallback and its user enums (local or
//! imported) shadowing lower-tier structures. The existing compile does not call it; the
//! second output types the lets written in a sub's braces with it, which no
//! template carries.

use std::collections::HashSet;

use reify_ast::{ParsedModule, TypeExpr};
use reify_core::Type;

use crate::compile_builder::ctx::CompilationCtx;
use crate::compile_builder::enums_phase;
use crate::compile_builder::resolution_context::{ResolutionContext, resolution_context};
use crate::name_env;
use crate::prelude_context::PreludeContext;
use crate::type_resolution::{
    EnumFallback, EnumShadow, EnumTable, ResolutionCtx, TypeAliasRegistry, resolve_type_expr,
};

/// What one module's written types resolve against.
#[doc(hidden)]
pub struct WrittenTypes {
    aliases: TypeAliasRegistry,
    structures: HashSet<String>,
    traits: HashSet<String>,
    /// The enums the module may name, the enum fallback.
    enum_fallback: EnumFallback,
    /// The user enums (local or imported) that shadow a lower-tier structure
    /// of their name; none of them counted generic, since a written type
    /// lowers no type-parameter head.
    enum_shadow: EnumShadow,
}

impl WrittenTypes {
    /// The resolver of `parsed`, a module compiled against `prelude`.
    pub fn of_module(parsed: &ParsedModule, prelude: &PreludeContext) -> Self {
        let mut resolution = resolution_context(CompilationCtx::new(), parsed, prelude);
        enums_phase::resolve_enum_variant_payloads(
            &mut resolution.ctx,
            parsed,
            resolution.prelude_refs,
        );
        // Outside a module compile no enum is hidden: every winner is nameable.
        let enum_fallback = EnumFallback::of(&EnumTable::all_nameable(
            name_env::bind_visible(&resolution.ctx.enum_defs, resolution.prelude_refs)
                .winners()
                .cloned()
                .collect(),
        ));
        let structures = structure_names(&resolution);
        let enum_shadow = EnumShadow::new(
            enums_phase::build_enum_shadow_set(&resolution.ctx, resolution.prelude_refs),
            HashSet::new(),
        );
        let ctx = resolution.ctx;
        Self {
            aliases: ctx.alias_registry,
            structures,
            traits: ctx.resolution_trait_names,
            enum_fallback,
            enum_shadow,
        }
    }

    /// The type `written` names, in a definition whose type parameters are
    /// `type_params`; `None` when it does not resolve.
    pub fn resolve(&self, written: &TypeExpr, type_params: &HashSet<String>) -> Option<Type> {
        resolve_type_expr(
            written,
            &ResolutionCtx::module(
                &self.aliases,
                &self.structures,
                &self.traits,
                &self.enum_shadow,
            )
            .with_enum_fallback(&self.enum_fallback)
                .with_plain_type_params(type_params),
            &mut Vec::new(),
        )
    }
}

/// The structure names the entities of a module resolve their types
/// against: the module's own entities, then every prelude template.
pub(crate) fn structure_names(resolution: &ResolutionContext<'_>) -> HashSet<String> {
    resolution
        .ctx
        .local_entity_names()
        .into_iter()
        .chain(
            resolution
                .prelude_refs
                .iter()
                .flat_map(|m| m.templates.iter().map(|t| t.name.clone())),
        )
        .collect()
}
