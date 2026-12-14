//! Phase-6 resolution enums: build the merged enum table used for type
//! resolution during the rest of compilation.
//!
//! Only module-local `enum_defs` enter the output `CompiledModule`;
//! `resolution_enums` is the strictly larger set used for resolving enum
//! references from inside the user's decls: every name bound by
//! [`crate::name_env`] (NS-P1), local enums first, one definition per name.
//! A name-directed lookup sees only the names [`name_env::bind_visible`] offers
//! (local enums, a direct import's `pub` enums, every std module's enums); a
//! type-directed one sees them all.

use std::collections::HashSet;

use reify_ast::{Declaration, EnumDecl, ParsedModule};
use reify_core::ty::Type;
use reify_core::{Diagnostic, DiagnosticCode, DiagnosticLabel};
use reify_ir::{EnumDef, EnumVariantDef, VariantPayload};

use crate::CompiledModule;
use crate::compile_builder::ctx::CompilationCtx;
use crate::name_env;
use crate::type_resolution::{
    HiddenEnumNameScope, LocalEnumShadowScope, convert_type_params, resolve_enum_type_with_args,
    resolve_type_expr_with_aliases, unresolved_alias_body_name,
};

/// The module's enum declarations, the `i`th declaring `enum_defs[i]`.
///
/// `pre_pass::collect_decl_refs` pushes one `EnumDef` per enum declaration, in
/// declaration order, so `ctx.enum_defs` aligns 1:1 with the parsed enums. Every
/// pass that pairs the two goes through here, which panics if they do not align
/// rather than let a `zip` truncate or mis-pair them.
fn enum_decls_aligned_with<'p>(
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

/// Re-lower each local enum's type-parameter head while `_shadow_scope` is live.
/// `collect_decl_refs` seeds the heads before the shadow set exists (the set is
/// built from that scan), so a default naming a local enum is lowered here
/// (#6399).
pub(crate) fn relower_enum_type_params(
    ctx: &mut CompilationCtx,
    parsed: &ParsedModule,
    _shadow_scope: &LocalEnumShadowScope,
) {
    let enum_decls = enum_decls_aligned_with(parsed, &ctx.enum_defs);
    for (enum_decl, enum_def) in enum_decls.into_iter().zip(ctx.enum_defs.iter_mut()) {
        enum_def.type_params = convert_type_params(&enum_decl.type_params);
    }
}

/// Resolve each enum variant's named-field payload `TypeExpr`s into the IR's
/// `VariantPayload::Named(Vec<(String, Type)>)` (task δ #3942).
///
/// `pre_pass::collect_decl_refs` seeds `ctx.enum_defs` with every variant mapped
/// to `EnumVariantDef::unit` — the AST named-field payload is dropped — because
/// the alias registry and the structure/trait name sets do not yet exist when
/// it runs (payload field types such as `Length` are stdlib type aliases that
/// need [`resolve_type_expr_with_aliases`]).
///
/// This phase, called after `aliases_phase::phase_aliases` +
/// `names_phase::build_resolution_names` (so `ctx.alias_registry`,
/// `ctx.resolution_structure_names`, and `ctx.resolution_trait_names` are
/// populated) and **before** [`bind_resolution_enums`] clones
/// `ctx.enum_defs` into `ctx.resolution_enums` (the set threaded into
/// `compile_expr`), rebuilds each variant's payload from the AST:
///   - `VariantPayload::Unit` (bare) stays `Unit`.
///   - `VariantPayload::Named` resolves every field `TypeExpr`. A field type
///     may name a builtin, alias, structure, trait, **or another enum**
///     (e.g. `NotConverged { reason: BudgetReason }`): enum names are not known
///     to `resolve_type_expr_with_aliases` (it returns `None` silently for an
///     unknown bare `Named`), so they are resolved by a chained `enum_names`
///     lookup that mirrors the struct-param (`entity.rs`) / trait-member
///     (`traits.rs`) enum fallback via `resolve_enum_type`. A type that resolves
///     to nothing draws an Error and becomes `Type::Error`, keeping the field
///     NAME so the downstream construction field-set check still sees it.
///
/// The AST enum declarations come from [`enum_decls_aligned_with`], so the
/// `i`th resolved variant list is written back to `ctx.enum_defs[i]`.
///
/// `prelude` is the effective prelude (empty under `#no_prelude`) so a payload
/// field may reference a prelude enum, exactly as a `param` type can. The enums
/// in scope are the ones the module may name: [`name_env::bind_visible`]'s.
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
    // { reason: BudgetReason }`). Owned `String`s (not `&str`) so the set does
    // not alias `enum_defs` during the mutable pass below.
    let enums_in_scope = name_env::bind_visible(&enum_defs, prelude);
    let enum_names: HashSet<String> = enums_in_scope.winners().map(|e| e.name.clone()).collect();

    let enum_decls = enum_decls_aligned_with(parsed, &enum_defs);

    // The in-scope `EnumDef`s as one slice, used to resolve a
    // generic-enum-with-type-args payload reference (e.g. `inner: Result<T,
    // T>`) against `resolve_enum_type_with_args`, which needs each candidate
    // enum's `name` and `type_params` (both already populated by
    // `collect_decl_refs`, before payload resolution runs) — the same
    // `enums_in_scope` binding `enum_names` above reads for the argless
    // bare-name arm.
    //
    // Built LAZILY (amendment: reviewer_comprehensive performance finding):
    // this is a full deep clone of every in-scope `EnumDef` (variants
    // included), and the with-type-args arm below is the only
    // consumer. Most compiles have no generic-enum-with-type-args payload
    // reference at all, so paying that clone unconditionally — this phase
    // runs on the GUI's hot recompile-on-edit path — would be wasted work.
    // `Option::get_or_insert_with` below computes it at most once per call,
    // on first need, and reuses it for every subsequent with-args reference
    // in the same module.
    let mut resolution_enum_defs_cache: Option<Vec<EnumDef>> = None;

    // Pass 1 (immutable over `enum_defs`): resolve every enum's variants.
    // Kept as a separate pass from the write-back below (rather than mutating
    // in place via `iter_mut`) because a self-/sibling-referential GENERIC
    // field — e.g. `left: Tree<T>` inside `enum Tree<T> { Node { left:
    // Tree<T>, .. } }` — resolves via [`resolve_enum_type_with_args`] (task γ
    // #4031 fix), which needs an IMMUTABLE view of the FULL `enum_defs` slice
    // (including the enum currently being processed, for its own
    // `type_params` arity) to build `Type::Applied`. That is incompatible
    // with also holding a mutable borrow of the same slice via `iter_mut`.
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
                        let ty = resolve_type_expr_with_aliases(
                            type_expr,
                            &type_param_names,
                            &ctx.alias_registry,
                            &mut ctx.diagnostics,
                            &ctx.resolution_structure_names,
                            &ctx.resolution_trait_names,
                        )
                        .or_else(|| {
                            // Enum-typed payload field (e.g.
                            // `NotConverged { reason: BudgetReason }`):
                            // `resolve_type_expr_with_aliases` resolves builtins,
                            // aliases, structures, and traits but NOT enum names
                            // (it returns `None` silently — no diagnostic — for an
                            // unknown bare `Named`). Chain enum resolution here,
                            // the same fallback struct-param (`entity.rs`) and
                            // trait-member (`traits.rs`) type resolution use.
                            match &type_expr.kind {
                                reify_ast::TypeExprKind::Named { name, type_args }
                                    if type_args.is_empty() =>
                                {
                                    // `enum_names` is this phase's PRIVATE enum
                                    // namespace — the ambient `RESOLUTION_ENUM_NAMES`
                                    // set (which the deferred alias arm in
                                    // `resolve_type_expr_with_aliases_kinded` consults)
                                    // is NOT installed here. So `type AL = Zq` reaches
                                    // this arm still spelled `AL`, and a raw
                                    // `enum_names.contains("AL")` misses the enum-ness
                                    // of its body. Hop the unresolved-alias chain to the
                                    // name the body ultimately spells, and key BOTH the
                                    // membership test and the resulting `Type::Enum` on
                                    // it, so the payload type equals the direct
                                    // spelling's (task 6259).
                                    //
                                    // Strictly additive: this runs only after
                                    // `resolve_type_expr_with_aliases` above already
                                    // returned `None`, a branch the direct spelling
                                    // never reaches. `unresolved_alias_body_name`
                                    // returns `None` for a non-alias (and for a
                                    // resolved / parametric / non-bare-`Named`-bodied
                                    // one), so the raw name is used unchanged there.
                                    let lookup = unresolved_alias_body_name(
                                        name,
                                        &ctx.alias_registry,
                                    )
                                    .unwrap_or_else(|| name.clone());
                                    if enum_names.contains(lookup.as_str()) {
                                        Some(Type::Enum(lookup))
                                    } else {
                                        None
                                    }
                                }
                                // Generic enum reference WITH type args — e.g. a
                                // self-/sibling-referential `left: Tree<T>` inside
                                // `enum Tree<T> { .. }` (task γ #4031 fix). The
                                // bare-name arm above only covers the ARGLESS case
                                // (a v0.4 legacy restriction predating generic
                                // enums, task β #4030). Reuse
                                // `resolve_enum_type_with_args` — the SAME resolver
                                // `entity.rs` param-type resolution falls back to —
                                // against the in-scope enums, as one slice
                                // lazily built into
                                // `resolution_enum_defs_cache` (covers
                                // self-reference, any sibling module-local
                                // generic enum, AND a generic PRELUDE enum
                                // referenced with type args, e.g. `inner:
                                // Result<T, T>`; it returns `None` when `name`
                                // isn't found in either set, so a
                                // genuinely-unknown name still falls through to
                                // `Type::Error` and the Error below).
                                reify_ast::TypeExprKind::Named { name, type_args }
                                    if !type_args.is_empty() =>
                                {
                                    let resolution_enum_defs = resolution_enum_defs_cache
                                        .get_or_insert_with(|| {
                                            enums_in_scope.winners().cloned().collect()
                                        })
                                        .as_slice();
                                    resolve_enum_type_with_args(
                                        name,
                                        type_args,
                                        resolution_enum_defs,
                                        &type_param_names,
                                        &ctx.alias_registry,
                                        &mut ctx.diagnostics,
                                        &ctx.resolution_structure_names,
                                        &ctx.resolution_trait_names,
                                        type_expr.span,
                                    )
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

/// The enums visible from `prelude` on its own (no local tier), one per name,
/// in [`name_env::bind_visible`] precedence order. Cached once by
/// [`PreludeContext::new`] for the parser's enum-name seed.
pub(crate) fn bind_prelude_enum_defs(prelude: &[&CompiledModule]) -> Vec<EnumDef> {
    name_env::bind_visible::<EnumDef>(&[], prelude)
        .winners()
        .cloned()
        .collect()
}

/// Run phase-6: `ctx.resolution_enums` becomes every enum name bound by
/// [`crate::name_env`] — module-local enums first, then the prelude winners —
/// so each type-directed `.find(|e| e.name == n)` consumer binds the NS-P1
/// winner. The bound names [`name_env::bind_visible`] does not offer (a direct
/// import's non-pub enums) are hidden from name-directed lookups for as long
/// as `ctx` lives.
pub(crate) fn bind_resolution_enums(ctx: &mut CompilationCtx, prelude: &[&CompiledModule]) {
    let bound = name_env::bind(&ctx.enum_defs, prelude.iter().copied());
    let visible = name_env::bind_visible(&ctx.enum_defs, prelude);
    let hidden = bound
        .winners()
        .filter(|e| visible.get(e.name.as_str()).is_none())
        .map(|e| e.name.clone())
        .collect();
    ctx.resolution_enums = bound.winners().cloned().collect();
    // Uninstall a previous binding first: dropping it after the new install
    // would restore its own predecessor over the new set.
    drop(ctx.hidden_enum_scope.take());
    ctx.hidden_enum_scope = Some(HiddenEnumNameScope::new(hidden));
}

/// Build the MODULE-LOCAL enum shadow set installed via
/// [`crate::type_resolution::LocalEnumShadowScope`] (task #5429; PRD
/// `docs/prds/v0_6/uniform-member-access.md` §4 M5 / D8): every module-local
/// non-generic `enum N` whose name is NOT also a module-local
/// structure/occurrence name.
///
/// Each part carries a rule:
/// - **`ctx.enum_defs`, not `ctx.resolution_enums`.** The former is module-local
///   only; the latter also carries the prelude's enums. A PRELUDE enum must never shadow a
///   LOCAL structure, or a user's own `structure def ThreadSystem` would be
///   silently retyped to the stdlib `enum ThreadSystem`
///   (`stdlib/ports_mechanical.ri:35`). Oracle:
///   `enum_ctor_param_binding_tests::prelude_enum_does_not_shadow_local_structure`.
/// - **Local structure/occurrence names subtracted.** A same-module
///   `structure def N` still beats a same-module `enum N`, so the
///   most-local-declaration-wins rule is applied conservatively — no behaviour
///   change where today's answer is at least defensible. Oracle:
///   `enum_ctor_param_binding_tests::local_structure_wins_over_same_named_local_enum`.
/// - **Non-generic enums only.** The override collapses a bare name to the
///   arity-erased `Type::Enum(N)`. A generic enum's bare name keeps its own
///   path and falls to the structure, and its applied form keeps
///   `Type::Applied`. Oracle:
///   `enum_ctor_param_binding_tests::generic_local_enum_does_not_shadow_prelude_structure`.
/// - **Never subtract `ctx.resolution_structure_names`.** That set also holds
///   the prelude's template names, so subtracting it would empty the shadow set
///   for exactly the motivating cases (`Fit`, `Appearance`) and silently undo
///   #5429. The local-only names come from
///   `CompilationCtx::local_template_name_iter` (introduced by #10070).
///
/// **Both inputs are final from `pre_pass::collect_decl_refs` onward**, so the
/// caller may install the resulting scope at ANY point after that phase and get
/// the same set: `collect_decl_refs` seeds both `ctx.enum_defs` and
/// `ctx.seen_entity_names`, and the only later phase that touches `ctx.enum_defs`
/// — [`resolve_enum_variant_payloads`] — rewrites PAYLOADS, never names.
///
/// Called once, by [`crate::compile_with_prelude_context_checked_with_config`], whose
/// install-site comment states where the scope is installed and why it is module-wide.
pub(crate) fn build_local_enum_shadow_set(ctx: &CompilationCtx) -> HashSet<String> {
    let local_structure_names: HashSet<&str> = ctx.local_template_name_iter().collect();
    ctx.enum_defs
        .iter()
        .filter(|e| e.type_params.is_empty())
        .map(|e| e.name.clone())
        .filter(|n| !local_structure_names.contains(n.as_str()))
        .collect()
}

/// The names of the module-local enums that declare type parameters, installed
/// beside the shadow set by
/// [`crate::type_resolution::LocalEnumShadowScope::with_generic_enums`]. Final from
/// `pre_pass::collect_decl_refs` onward, like the shadow set's inputs:
/// [`relower_enum_type_params`] re-lowers a head's defaults, never its arity.
pub(crate) fn build_generic_local_enum_set(ctx: &CompilationCtx) -> HashSet<String> {
    ctx.enum_defs
        .iter()
        .filter(|e| !e.type_params.is_empty())
        .map(|e| e.name.clone())
        .collect()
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
        assert_eq!(field, Type::Enum("Pick".into()));
        assert!(errors.is_empty(), "no Error expected, got {errors:?}");
    }

    #[test]
    fn a_payload_field_naming_a_direct_imports_non_pub_enum_is_unresolved() {
        let (field, errors) = importer_payload_field("enum Pick { Left, Right }\n");
        assert_eq!(field, Type::Error);
        assert_eq!(errors, ["unresolved type: Pick"]);
    }

    /// `relower_enum_type_params` lowers an enum head's defaults under the
    /// module's shadow: a default naming a local enum becomes that enum, except a
    /// generic one, which keeps the `StructureRef` fallback. With no prelude the
    /// shadow set still holds every local enum.
    #[test]
    fn an_enum_head_default_naming_a_local_enum_is_relowered_under_the_shadow() {
        let module = compile_at(
            "entry",
            "enum Fit { A }\n\
             enum Opt<U> { S { v: U }, N }\n\
             enum Holder<T = Fit, G = Opt> { H { v: T }, Empty }\n",
            &[],
        );
        let holder = module
            .enum_defs
            .iter()
            .find(|e| e.name == "Holder")
            .expect("the module compiles its own enum");
        let defaults: Vec<_> = holder.type_params.iter().map(|p| &p.default).collect();
        assert_eq!(
            defaults,
            [
                &Some(Type::Enum("Fit".into())),
                &Some(Type::StructureRef("Opt".into())),
            ]
        );
    }
}
