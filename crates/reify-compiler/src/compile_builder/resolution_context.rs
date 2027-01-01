//! The resolution context a module's compile resolves written names in: its
//! effective prelude, its declarations, its units and type aliases, and the
//! structure and trait names its types resolve against. The full compile and
//! `module_trait_contracts` both build it here, so the two resolve alike.

use reify_ast::ParsedModule;

use crate::compile_builder::ctx::CompilationCtx;
use crate::compile_builder::module_env::ModuleEnvs;
use crate::compile_builder::pre_pass::DeclRefs;
use crate::prelude_context::PreludeContext;
use crate::types::CompiledModule;

/// A module's resolution context; `ctx.enum_shadow` holds its enum shadow.
pub(crate) struct ResolutionContext<'a> {
    pub(crate) ctx: CompilationCtx,
    pub(crate) decl_refs: DeclRefs<'a>,
    /// The prelude, or none under `#no_prelude`.
    pub(crate) prelude_refs: &'a [&'a CompiledModule],
}

/// The resolution context of `parsed`, compiled against `prelude`, built on
/// `compile_ctx`. `envs` holds the prelude's modules, in whose environments the
/// bodies of its aliases are read.
pub(crate) fn resolution_context<'a>(
    mut compile_ctx: CompilationCtx,
    parsed: &'a ParsedModule,
    prelude: &'a PreludeContext<'_>,
    envs: &ModuleEnvs<'_>,
) -> ResolutionContext<'a> {
    // Respect #no_prelude: if the pragma is present, treat as empty prelude.
    let prelude_refs: &[&CompiledModule] =
        crate::compile_builder::pre_pass::effective_prelude(parsed, prelude.modules());

    let decl_refs = crate::compile_builder::pre_pass::collect_decl_refs(&mut compile_ctx, parsed);

    // #5429 / PRD docs/prds/v0_6/uniform-member-access.md §4 M5, D8: a user enum
    // (local, or a direct/re-exported import's pub enum) `enum N` shadows a same-named
    // LOWER-tier `structure def N` in declared-type positions, so `enum Fit` +
    // `param fit : Fit` lowers to Type::Enum("Fit") rather than being conflated with
    // std.tolerancing's `structure def Fit` (`stdlib/tolerancing.ri`). A structure of
    // the same or a higher tier wins. The membership rule lives in ONE
    // place — `name_env::enums_shadowing_templates`, adapted by
    // `enums_phase::enum_shadow`. Oracles:
    // tests/harness_langcore/enum_ctor_param_binding_tests.rs.
    //
    // WHOLE-MODULE, deliberately not per-phase. Every phase below that
    // lowers a declared type name must agree on what `Fit` means: `phase_fn_signatures`
    // and `phase_traits` run BEFORE `phase_entities`, so scoping this to
    // `phase_entities` alone made a trait requirement / fn signature param keep
    // `Type::StructureRef("Fit")` while the conforming structure's param became
    // `Type::Enum("Fit")` — conformance and overload resolution then rejected the
    // pair, turning a previously-WARNING module into a hard ERROR (esc-5429-1).
    //
    // Set immediately after `collect_decl_refs`, the earliest point at which
    // both set inputs are final, so it also covers `resolve_enum_variant_payloads`:
    // outside it a payload field typed by a shadowed name lowers to
    // `Type::StructureRef(N)` (#6394; PRD docs/prds/v0_6/enum-shadow-coherence.md §2 R4,
    // §3 D1). The enum type-parameter heads `collect_decl_refs` seeded without it
    // are lowered again by `phase_type_param_defaults` below.
    // It also holds the module's generic enums, which a type-parameter
    // default does not lower to the shadowing enum (#6399; see
    // `type_resolution::EnumShadow`). Both sets derive from
    // ONE call to the name-environment policy point, `name_env::enums_shadowing_templates`
    // (same PRD §3 D8, §5 C4). Whether a local structure outranks a local enum belongs
    // to #5920.
    compile_ctx.enum_shadow =
        crate::compile_builder::enums_phase::enum_shadow(&compile_ctx, prelude_refs);

    crate::compile_builder::units_phase::phase_units(
        &mut compile_ctx,
        prelude_refs,
        &decl_refs.unit_refs,
    );
    // Mirror the `resolution_enums` gate (`compile_with_prelude_context_checked_with_config`
    // passes `prelude_refs` to `enums_phase::bind_resolution_enums`): when prelude_refs
    // is empty (#no_prelude pragma or empty prelude), pass &[] so prelude aliases
    // are not seeded — consistent with how units, enums, traits, and functions
    // suppress prelude contribution when the pragma is active.
    let prelude_aliases = if prelude_refs.is_empty() {
        &[][..]
    } else {
        // Prelude-vs-prelude pub alias collisions, as `name_env` bound them when
        // the PreludeContext was built (`prelude_context` § "Cross-prelude
        // collision policy").
        compile_ctx
            .diagnostics
            .extend_from_slice(prelude.pub_alias_collision_warnings());
        prelude.pub_aliases()
    };
    crate::compile_builder::aliases_phase::phase_aliases(
        &mut compile_ctx,
        prelude_aliases,
        &decl_refs.alias_refs,
        envs,
    );

    // Pre-compute the structure/trait name sets BEFORE resolving enum-variant
    // payloads and before cloning enum_defs into resolution_enums: a variant
    // field type may name a structure or trait (not just an alias), and
    // `resolve_enum_variant_payloads` reads `ctx.resolution_ctors` /
    // `ctx.resolution_trait_names`. `build_resolution_names` has no dependency
    // on `resolution_enums`, so running it ahead of the enum clone is
    // order-safe (its consumers — phase_fn_signatures/phase_traits — run later).
    crate::compile_builder::names_phase::build_resolution_names(
        &mut compile_ctx,
        prelude_refs,
        &decl_refs,
    );

    // Every written type-parameter default, through the full resolver, once the
    // aliases, constructors and trait names above all exist (#5994).
    crate::compile_builder::type_param_defaults_phase::phase_type_param_defaults(
        &mut compile_ctx,
        parsed,
        prelude_refs,
    );

    ResolutionContext {
        ctx: compile_ctx,
        decl_refs,
        prelude_refs,
    }
}
