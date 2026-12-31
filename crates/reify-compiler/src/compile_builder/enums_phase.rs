//! Phase-6 resolution enums: build the merged enum table used for type
//! resolution during the rest of compilation.
//!
//! Only module-local `enum_defs` enter the output `CompiledModule`;
//! `resolution_enums` is the strictly larger set used for resolving enum
//! references from inside the user's decls: every name bound by
//! [`crate::name_env`] (NS-P1), local enums first, one definition per name.
//! A name-directed lookup sees only the names [`name_env::bind_visible`](crate::name_env::bind_visible) offers
//! (local enums, a direct import's `pub` enums, every std module's enums); a
//! type-directed one sees them all.

use std::collections::{HashMap, HashSet};

use reify_ast::{Declaration, EnumDecl, ParsedModule};
use reify_core::ty::Type;
use reify_core::{DefRef, Diagnostic, DiagnosticCode, DiagnosticLabel};
use reify_ir::{EnumDef, EnumVariantDef, VariantPayload};

use crate::compile_builder::ctx::CompilationCtx;
use crate::compile_builder::module_env::{ModuleEnv, OwnDefinitions};
use crate::type_resolution::{
    EnumShadow, ResolutionCtx, resolve_argless_enum_annotation, resolve_type_expr,
    unresolved_alias_body_name,
};
use crate::types::CompiledModule;

/// The module's enum declarations, the `i`th declaring `enum_defs[i]`.
///
/// `pre_pass::collect_decl_refs` pushes one `EnumDef` per enum declaration, in
/// declaration order, so `ctx.enum_defs` aligns 1:1 with the parsed enums. Every
/// pass that pairs the two goes through here, which panics if they do not align
/// rather than let a `zip` truncate or mis-pair them.
pub(crate) fn enum_decls_aligned_with<'p>(
    parsed: &'p ParsedModule,
    enum_defs: &[EnumDef],
) -> Vec<&'p EnumDecl> {
    let enum_decls: Vec<&EnumDecl> = parsed
        .declarations
        .iter()
        .filter_map(|d| match d {
            Declaration::Enum(e) => Some(e),
            _ => None,
        })
        .collect();
    let decl_names = enum_decls.iter().map(|e| e.name.as_str());
    let def_names = enum_defs.iter().map(|e| e.name.as_str());
    assert!(
        decl_names.eq(def_names),
        "ctx.enum_defs {:?} must align 1:1 with the parsed enum declarations {:?}",
        enum_defs.iter().map(|e| &e.name).collect::<Vec<_>>(),
        enum_decls.iter().map(|e| &e.name).collect::<Vec<_>>(),
    );
    enum_decls
}

/// Resolve each enum variant's named-field payload `TypeExpr`s into the IR's
/// `VariantPayload::Named(Vec<(String, Type)>)` (task δ #3942).
///
/// `pre_pass::collect_decl_refs` seeds `ctx.enum_defs` with every variant mapped
/// to `EnumVariantDef::unit` — the AST named-field payload is dropped — because
/// the alias registry and the structure/trait name sets do not yet exist when
/// it runs (payload field types such as `Length` are stdlib type aliases that
/// need [`resolve_type_expr`]).
///
/// This phase, called after `aliases_phase::phase_aliases` +
/// `names_phase::build_resolution_names` (so `ctx.alias_registry`,
/// `ctx.resolution_ctors`, and `ctx.resolution_trait_names` are
/// populated) and **before** [`bind_resolution_enums`] clones
/// `ctx.enum_defs` into `ctx.resolution_enums` (the set threaded into
/// `compile_expr`), rebuilds each variant's payload from the AST:
///   - `VariantPayload::Unit` (bare) stays `Unit`.
///   - `VariantPayload::Named` resolves every field `TypeExpr`. A field type
///     may name a builtin, alias, structure, trait, **or another enum**
///     (e.g. `NotConverged { reason: BudgetReason }`): an applied enum binds in
///     the shared resolver's applied-enum arm; a bare enum name is not known to
///     `resolve_type_expr` here (the payload context carries no enum fallback,
///     so it returns `None` silently), so it is resolved by a chained
///     `enums_in_scope` lookup through `resolve_argless_enum_annotation`, the
///     arity rule every bare enum annotation takes. A type that resolves
///     to nothing draws an Error and becomes `Type::Error`, keeping the field
///     NAME so the downstream construction field-set check still sees it.
///
/// The AST enum declarations come from [`enum_decls_aligned_with`], so the
/// `i`th resolved variant list is written back to `ctx.enum_defs[i]`.
///
/// `prelude` is the effective prelude (empty under `#no_prelude`) so a payload
/// field may reference a prelude enum, exactly as a `param` type can. The enums
/// in scope are the ones the module may name: [`name_env::bind_visible`](crate::name_env::bind_visible)'s.
pub(crate) fn resolve_enum_variant_payloads(
    ctx: &mut CompilationCtx,
    parsed: &ParsedModule,
    prelude: &[&CompiledModule],
) {
    // Move enum_defs out so the per-field resolution can borrow the other
    // (disjoint) ctx fields — alias_registry, diagnostics, resolution name sets
    // — without aliasing the enum_defs we are rebuilding.
    let mut enum_defs = std::mem::take(&mut ctx.enum_defs);

    // Enums in scope for variant-payload field types: every module-local enum
    // PLUS every visible prelude enum that wins its name, so a payload field can
    // reference a sibling or prelude enum (e.g. `ConvergenceStatus.NotConverged
    // { reason: BudgetReason }`). It borrows `enum_defs` through pass 1 only;
    // the write-back in pass 2 starts after its last use.
    let enum_env = ModuleEnv::of(
        OwnDefinitions::none(&ctx.module).with_enums(&enum_defs),
        prelude,
    );
    let enums_in_scope = enum_env.enums().visible();

    let enum_decls = enum_decls_aligned_with(parsed, &enum_defs);

    // Pass 1 (immutable over `enum_defs`): resolve every enum's variants.
    // Kept as a separate pass from the write-back below (rather than mutating
    // in place via `iter_mut`) because the bare-enum arm reads each in-scope
    // enum's `type_params` through `enums_in_scope`, an IMMUTABLE view of the
    // FULL `enum_defs` slice (including the enum currently being processed).
    // That is incompatible with also holding a mutable borrow of the same
    // slice via `iter_mut`.
    let mut new_variants_by_enum: Vec<Vec<EnumVariantDef>> = Vec::with_capacity(enum_defs.len());
    for enum_decl in enum_decls {
        // Type parameters declared on the enum head (`enum Maybe<T>`) are in
        // scope for the variant field types (`Some { value: T }`); empty for the
        // common non-generic enum.
        let type_param_names: HashSet<String> = enum_decl
            .type_params
            .iter()
            .map(|tp| tp.name.clone())
            .collect();

        let mut new_variants = Vec::with_capacity(enum_decl.variants.len());
        for v in &enum_decl.variants {
            let payload = match &v.payload {
                reify_ast::VariantPayload::Unit => VariantPayload::Unit,
                reify_ast::VariantPayload::Named(fields) => {
                    let mut resolved = Vec::with_capacity(fields.len());
                    for (field_name, type_expr) in fields {
                        // Direct field accesses on `ctx` borrow disjoint fields,
                        // so `&ctx.alias_registry` and `&mut ctx.diagnostics`
                        // coexist (split borrows).
                        let payload_ctx = ResolutionCtx::module(
                            &ctx.alias_registry,
                            &ctx.resolution_ctors,
                            &ctx.resolution_trait_names,
                            &ctx.enum_shadow,
                        )
                        .with_plain_type_params(&type_param_names);
                        let ty = resolve_type_expr(type_expr, &payload_ctx, &mut ctx.diagnostics)
                        .or_else(|| {
                            // Bare enum-typed payload field (e.g.
                            // `NotConverged { reason: BudgetReason }`):
                            // `payload_ctx` carries no enum fallback, so
                            // `resolve_type_expr` returns `None` silently — no
                            // diagnostic — for a bare enum name. An APPLIED enum
                            // (`left: Tree<T>`, `inner: Result<T, T>`) never
                            // reaches here: the shared resolver binds it through
                            // its applied-enum arm (task 9358 α₁).
                            match &type_expr.kind {
                                reify_ast::TypeExprKind::Named { name, type_args }
                                    if type_args.is_empty() =>
                                {
                                    // `enums_in_scope` is this phase's PRIVATE enum
                                    // namespace — `payload_ctx` carries no enum
                                    // fallback (which the deferred alias arm in
                                    // `resolve_type_expr` consults). So `type AL = Zq` reaches
                                    // this arm still spelled `AL`, and a raw
                                    // `enums_in_scope.get("AL")` misses the enum-ness
                                    // of its body. Hop the unresolved-alias chain to the
                                    // name the body ultimately spells, and key BOTH the
                                    // lookup and the resulting enum type on it, so the
                                    // payload type equals the direct spelling's
                                    // (task 6259).
                                    //
                                    // Strictly additive: this runs only after
                                    // `resolve_type_expr` above already
                                    // returned `None`, a branch the direct spelling
                                    // never reaches. `unresolved_alias_body_name`
                                    // returns `None` for a non-alias (and for a
                                    // resolved / parametric / non-bare-`Named`-bodied
                                    // one), so the raw name is used unchanged there.
                                    //
                                    // A bare GENERIC enum takes the arity rule here
                                    // as in every other annotation position (#8098
                                    // position 1): its defaults fill it, or it is the
                                    // coded arity error and `Type::Error`.
                                    let lookup = unresolved_alias_body_name(
                                        name,
                                        &ctx.alias_registry,
                                    )
                                    .unwrap_or_else(|| name.clone());
                                    enums_in_scope.get(lookup.as_str()).map(|def| {
                                        resolve_argless_enum_annotation(
                                            &def.def_ref(),
                                            &def.type_params,
                                            &mut ctx.diagnostics,
                                            type_expr.span,
                                        )
                                    })
                                }
                                _ => None,
                            }
                        })
                        .unwrap_or_else(|| {
                            // Every anti-cascade path above (bare `Scalar`, nested
                            // structure/alias/dim-kind failures) already returns
                            // `Some(Type::Error)` with its own diagnostic, so a
                            // genuinely-unknown name is the only way to reach this
                            // arm — no double-report. A generic enum's message
                            // also names its declared type parameters, mirroring
                            // `FnUnknownTypeParam`; a non-generic enum's reads as
                            // a `param` type's does (`entity.rs`), so a payload
                            // field naming a direct import's non-pub enum is
                            // rejected with the same `unresolved type` text.
                            //
                            // The `_ => None` arm above also lets non-`Named`
                            // `type_expr` shapes reach here — a `Function` type
                            // with an unresolvable param/return (`(Bad) -> T`) or
                            // a `DimensionalOp` (`Length / Time`) that fails to
                            // resolve — so both messages print the whole type.
                            let diagnostic = if type_param_names.is_empty() {
                                Diagnostic::error(format!("unresolved type: {type_expr}"))
                                    .with_code(DiagnosticCode::UnresolvedType)
                            } else {
                                Diagnostic::error(format!(
                                    "type '{}' in variant '{}' of generic enum '{}' is not a declared type parameter or a known type",
                                    type_expr, v.name, enum_decl.name
                                ))
                                .with_code(DiagnosticCode::EnumUnknownTypeParam)
                            };
                            ctx.diagnostics.push(diagnostic.with_label(
                                DiagnosticLabel::new(type_expr.span, "unknown type name"),
                            ));
                            Type::Error
                        });
                        resolved.push((field_name.clone(), ty));
                    }
                    VariantPayload::Named(resolved)
                }
            };
            new_variants.push(EnumVariantDef {
                name: v.name.clone(),
                payload,
            });
        }
        new_variants_by_enum.push(new_variants);
    }

    // Pass 2 (mutable): write the resolved variants back.
    for (enum_def, new_variants) in enum_defs.iter_mut().zip(new_variants_by_enum) {
        enum_def.variants = new_variants;
    }

    ctx.enum_defs = enum_defs;
}

/// The enums visible from a tier env (no local enum), one per name, in
/// [`name_env::bind_visible`](crate::name_env::bind_visible) precedence order. Cached once by
/// [`PreludeContext::new`] for the parser's enum-name seed.
/// [`PreludeContext::new`]: crate::prelude_context::PreludeContext::new
pub(crate) fn bind_prelude_enum_defs(tier_env: &ModuleEnv<'_>) -> Vec<EnumDef> {
    tier_env.enums().visible().winners().cloned().collect()
}

/// Run phase-6: `ctx.resolution_enums` becomes every enum name bound by
/// [`crate::name_env`] — module-local enums first, then the prelude winners —
/// one definition per name, the NS-P1 winner. An enum's type names its
/// definition, so a type-directed read finds it here only when it is that
/// winner, and otherwise in the module that declares it
/// (`CompilationScope::enum_definition`). The bound names [`name_env::bind_visible`](crate::name_env::bind_visible) does not offer (a direct
/// import's non-pub enums) are hidden from name-directed lookups: the table
/// carries them as its hide set. The table is the env's own
/// ([`ModuleEnv::resolution_enums`]), so a scope over the module's env resolves
/// enums by the same rule.
pub(crate) fn bind_resolution_enums(ctx: &mut CompilationCtx, prelude: &[&CompiledModule]) {
    let env = ModuleEnv::of(
        OwnDefinitions::none(&ctx.module).with_enums(&ctx.enum_defs),
        prelude,
    );
    ctx.resolution_enums = env.into_resolution_enums();
}

/// The enum shadow of this module's compile. It is drawn from ONE
/// [`enums_shadowing`] result: the shadow set ([`build_enum_shadow_set`]'s
/// names, each with the enum it means), and its generic members, which a type-parameter default does not
/// lower to the bare enum (#6399; see [`EnumShadow`]).
///
/// **Generic enums are shadow-set members.** A bare generic name shadows like a
/// plain one and takes the arity check in
/// `type_resolution::resolve_fallback_bare_enum` (spec §3.9.2, ruling
/// esc-6955-5). Oracles:
/// `enum_ctor_param_binding_tests::generic_local_enum_shadows_prelude_structure`
/// and #8013's binder row.
///
/// **Every input is final from `pre_pass::collect_decl_refs` onward**, so the
/// caller may build it at ANY point after that phase and get the same
/// sets: `collect_decl_refs` seeds both `ctx.enum_defs` and
/// `ctx.seen_entity_names`, the later phases that touch `ctx.enum_defs` —
/// [`resolve_enum_variant_payloads`] and the `type_param_defaults` phase —
/// rewrite PAYLOADS and head defaults, never names or arity, and `prelude` is
/// fixed before it is built, so the generic members are final too.
/// `ctx.resolution_enums` is still EMPTY when it is built, which is
/// why the imported enums are bound from `prelude` through [`name_env`](crate::name_env) rather
/// than read from `ctx`.
pub(crate) fn enum_shadow(ctx: &CompilationCtx, prelude: &[&CompiledModule]) -> EnumShadow {
    let local_template_names = local_template_names(ctx);
    enum_shadow_of(&shadow_env(ctx, &local_template_names, prelude))
}

/// The enum shadow of the module `env` is the environment of.
pub(crate) fn enum_shadow_of(env: &ModuleEnv<'_>) -> EnumShadow {
    let shadowing = env.shadowing_enums();
    let generic = shadowing
        .iter()
        .filter(|e| !e.type_params.is_empty())
        .map(|e| e.name.clone())
        .collect();
    EnumShadow::new(by_name(shadowing), generic)
}

/// Each of `enums` by its name.
fn by_name(enums: &[&EnumDef]) -> HashMap<String, DefRef> {
    enums
        .iter()
        .map(|e| (e.name.clone(), e.def_ref()))
        .collect()
}

/// The shadow set alone: the enums a bare type name means over a
/// same-named template, by name, for a region that lowers no type-parameter head. The
/// membership rule is [`name_env::enums_shadowing_templates`](crate::name_env::enums_shadowing_templates); this adapts
/// [`CompilationCtx`] to it, as [`enum_shadow`] does.
pub(crate) fn build_enum_shadow_set(
    ctx: &CompilationCtx,
    prelude: &[&CompiledModule],
) -> HashMap<String, DefRef> {
    let local_template_names = local_template_names(ctx);
    by_name(shadow_env(ctx, &local_template_names, prelude).shadowing_enums())
}

/// The names the module's own templates define, before they are compiled.
///
/// They come from `CompilationCtx::local_template_name_iter` (introduced by
/// #10070), never `ctx.resolution_ctors`' structure names: that set also holds
/// the prelude's template names, which [`name_env::enums_shadowing_templates`](crate::name_env::enums_shadowing_templates)
/// ranks by tier itself. Passed as local, they would outrank every enum and
/// empty the shadow set for exactly the motivating cases (`Fit`,
/// `Appearance`), silently undoing #5429.
fn local_template_names(ctx: &CompilationCtx) -> HashSet<&str> {
    ctx.local_template_name_iter().collect()
}

/// The env whose [`ModuleEnv::shadowing_enums`] is the module's shadow set:
/// its own enums, its declared template names and `prelude`.
fn shadow_env<'a>(
    ctx: &'a CompilationCtx,
    local_template_names: &'a HashSet<&'a str>,
    prelude: &[&'a CompiledModule],
) -> ModuleEnv<'a> {
    ModuleEnv::of(
        OwnDefinitions::none(&ctx.module)
            .with_enums(&ctx.enum_defs)
            .with_template_names(local_template_names),
        prelude,
    )
}

#[cfg(test)]
mod tests {
    use reify_core::{ModulePath, Severity};

    use super::*;

    fn compile_at(path: &str, src: &str, prelude: &[CompiledModule]) -> CompiledModule {
        let parsed = reify_syntax::parse(src, ModulePath::single(path));
        assert!(
            parsed.errors.is_empty(),
            "fixture must parse: {:?}",
            parsed.errors
        );
        crate::compile_with_prelude(&parsed, prelude)
    }

    /// The type of an importer's payload field `p : Pick`, and the importer's
    /// Errors, when its one import `hidden` declares `pick_decl`.
    fn importer_payload_field(pick_decl: &str) -> (Type, Vec<String>) {
        let hidden = compile_at("hidden", pick_decl, &[]);
        let entry = compile_at("entry", "enum Mine { V { p: Pick }, N }\n", &[hidden]);
        let mine = entry
            .enum_defs
            .iter()
            .find(|e| e.name == "Mine")
            .expect("the importer compiles its own enum");
        let VariantPayload::Named(fields) = &mine.variants[0].payload else {
            panic!("variant V has a named payload: {:?}", mine.variants[0]);
        };
        let errors = entry
            .diagnostics
            .iter()
            .filter(|d| d.severity == Severity::Error)
            .map(|d| d.message.clone())
            .collect();
        (fields[0].1.clone(), errors)
    }

    #[test]
    fn a_payload_field_is_typed_by_a_direct_imports_pub_enum() {
        let (field, errors) = importer_payload_field("pub enum Pick { Left, Right }\n");
        let pick = DefRef::new(ModulePath::single("hidden"), "Pick");
        assert_eq!(field, Type::Enum(pick));
        assert!(errors.is_empty(), "no Error expected, got {errors:?}");
    }

    #[test]
    fn a_payload_field_naming_a_direct_imports_non_pub_enum_is_unresolved() {
        let (field, errors) = importer_payload_field("enum Pick { Left, Right }\n");
        assert_eq!(field, Type::Error);
        assert_eq!(errors, ["unresolved type: Pick"]);
    }
}
