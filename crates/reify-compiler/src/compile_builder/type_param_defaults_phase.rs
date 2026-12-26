//! Type-parameter defaults at their definition (#5994): once a module's names
//! are bound, every written type-parameter default the module declares is
//! lowered through the full resolver, and reported there, once.

use reify_ast::{Declaration, MemberDecl, ParsedModule, TypeParamDecl};

use crate::compile_builder::ctx::CompilationCtx;
use crate::compile_builder::enums_phase::enum_decls_aligned_with;
use crate::compile_builder::module_env::{ModuleEnv, OwnDefinitions};
use crate::type_resolution::{EnumFallback, EnumTable, ResolutionCtx, lower_type_params};
use crate::types::CompiledModule;

/// Lowers every written type-parameter list of `parsed` that has a default
/// through [`lower_type_params`] under the module's context, reporting into
/// `ctx.diagnostics`. This is the one place a default's diagnostics are
/// reported; the compile sites lower their heads with the diagnostics dropped.
///
/// The enum heads are written back to `ctx.enum_defs` first, because the enum
/// fallback the other lists resolve a bare enum through carries each enum's
/// head; the alias heads are then written back to `ctx.alias_registry`.
pub(crate) fn phase_type_param_defaults(
    ctx: &mut CompilationCtx,
    parsed: &ParsedModule,
    prelude: &[&CompiledModule],
) {
    let enum_decls = enum_decls_aligned_with(parsed, &ctx.enum_defs);
    let alias_decls: Vec<_> = parsed
        .declarations
        .iter()
        .filter_map(|d| match d {
            Declaration::TypeAlias(a) if has_default(&a.type_params) => Some(a),
            _ => None,
        })
        .collect();
    let mut other_lists = other_type_param_lists(parsed);
    other_lists.retain(|list| has_default(list));
    if alias_decls.is_empty()
        && other_lists.is_empty()
        && !enum_decls.iter().any(|e| has_default(&e.type_params))
    {
        return;
    }

    // `module_ctx` borrows all of `ctx`, so each step reports into this vector.
    let mut diagnostics = Vec::new();

    // 1. Enum heads, all lowered before any is written back.
    let fallback = module_enum_fallback(ctx, prelude);
    let enum_heads: Vec<_> = {
        let rctx = module_ctx(ctx, &fallback);
        enum_decls
            .iter()
            .map(|e| {
                has_default(&e.type_params)
                    .then(|| lower_type_params(&e.type_params, &rctx, &mut diagnostics))
            })
            .collect()
    };
    for (enum_def, head) in ctx.enum_defs.iter_mut().zip(enum_heads) {
        if let Some(head) = head {
            enum_def.type_params = head;
        }
    }

    // 2. The fallback again, over the written-back enum heads.
    let fallback = module_enum_fallback(ctx, prelude);

    // 3. Alias heads, all lowered before any is written back.
    let alias_heads: Vec<_> = {
        let rctx = module_ctx(ctx, &fallback);
        alias_decls
            .iter()
            .map(|a| lower_type_params(&a.type_params, &rctx, &mut diagnostics))
            .collect()
    };
    for (alias_decl, head) in alias_decls.into_iter().zip(alias_heads) {
        ctx.alias_registry
            .set_declared_type_params(&alias_decl.name, alias_decl.span, head);
    }

    // 4. Every other list, reported only: its compile site lowers it again.
    let rctx = module_ctx(ctx, &fallback);
    for list in other_lists {
        lower_type_params(list, &rctx, &mut diagnostics);
    }
    ctx.diagnostics.append(&mut diagnostics);
}

fn has_default(list: &[TypeParamDecl]) -> bool {
    list.iter().any(|param| param.default.is_some())
}

/// The module's resolution context, with `fallback` as its enum fallback.
fn module_ctx<'c>(ctx: &'c CompilationCtx, fallback: &'c EnumFallback) -> ResolutionCtx<'c> {
    ResolutionCtx::module(
        &ctx.alias_registry,
        &ctx.resolution_ctors,
        &ctx.resolution_trait_names,
        &ctx.enum_shadow,
    )
    .with_enum_fallback(fallback)
}

/// The enum fallback over every enum the module may name, its own and the
/// prelude's, built as `WrittenTypes::of_module` builds it: this phase runs
/// before `bind_resolution_enums` has filled `ctx.resolution_enums`.
fn module_enum_fallback(ctx: &CompilationCtx, prelude: &[&CompiledModule]) -> EnumFallback {
    let enum_env = ModuleEnv::of(
        OwnDefinitions::none(&ctx.module).with_enums(&ctx.enum_defs),
        prelude,
    );
    EnumFallback::of(&EnumTable::all_nameable(
        enum_env.enums().visible().winners().cloned().collect(),
    ))
}

/// Every written type-parameter list `parsed` declares other than an enum's or
/// an alias's, each once, in source order: each declaration's own, each
/// purpose-nested structure's, and each member function's.
fn other_type_param_lists(parsed: &ParsedModule) -> Vec<&[TypeParamDecl]> {
    let mut lists: Vec<&[TypeParamDecl]> = Vec::new();
    for declaration in &parsed.declarations {
        match declaration {
            Declaration::Structure(s) => lists.push(&s.type_params),
            Declaration::Occurrence(o) => lists.push(&o.type_params),
            Declaration::Function(f) => lists.push(&f.type_params),
            Declaration::Trait(t) => lists.push(&t.type_params),
            Declaration::Purpose(p) => {
                lists.push(&p.type_params);
                lists.extend(p.structures.iter().map(|s| s.type_params.as_slice()));
            }
            Declaration::Constraint(c) => lists.push(&c.type_params),
            Declaration::Joint(j) => lists.push(&j.type_params),
            Declaration::Enum(_)
            | Declaration::TypeAlias(_)
            | Declaration::Import(_)
            | Declaration::Field(_)
            | Declaration::Unit(_)
            | Declaration::Default(_)
            | Declaration::Module(_) => {}
        }
        for scope in declaration.member_scopes() {
            lists.extend(scope.members.iter().filter_map(|member| match member {
                MemberDecl::Fn(f) => Some(f.type_params.as_slice()),
                _ => None,
            }));
        }
    }
    lists
}
