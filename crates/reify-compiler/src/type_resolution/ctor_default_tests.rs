//! Written type-parameter defaults padded at a use site (PRD
//! docs/prds/v0_6/generic-instantiation-and-call-binding.md §5 D2).
//!
//! A local constructor's written defaults reach a use site through
//! `ctor_type_params`: a default that resolves replaces `provisional_type_params`'
//! lowering, one that does not resolve keeps the lowering silently, and a
//! constructor padded while one of its own defaults is being resolved takes the
//! lowering only, so a self-referential default terminates. Each behaviour is
//! observed here through the padded `Applied` that `resolve_type_expr` returns.

use std::collections::HashSet;

use reify_core::{Diagnostic, SourceSpan, Type};

use super::{EnumShadow, ResolutionCtx, TypeAliasRegistry, resolve_type_expr};
use crate::type_ctor_table::{CtorTypeParams, TypeCtorTable};

/// `name<args>` with a synthetic zero span.
fn named(name: &str, args: Vec<reify_ast::TypeExpr>) -> reify_ast::TypeExpr {
    reify_ast::TypeExpr {
        kind: reify_ast::TypeExprKind::Named {
            name: name.to_string(),
            type_args: args,
        },
        span: SourceSpan::new(0, 0),
    }
}

/// A written type parameter `name` with no bounds and an optional default.
fn decl(name: &str, default: Option<reify_ast::TypeExpr>) -> reify_ast::TypeParamDecl {
    reify_ast::TypeParamDecl {
        name: name.to_string(),
        bounds: vec![],
        default,
        span: SourceSpan::new(0, 0),
    }
}

/// `use_site` resolved in a module context whose one structure is `ctor`,
/// declared with the written parameters `decls`; with the diagnostics raised.
fn resolve_use(
    ctor: &str,
    decls: Vec<reify_ast::TypeParamDecl>,
    use_site: &reify_ast::TypeExpr,
) -> (Option<Type>, Vec<Diagnostic>) {
    let table = TypeCtorTable::new([(ctor.to_string(), CtorTypeParams::Written(decls))], []);
    let aliases = TypeAliasRegistry::new();
    let traits = HashSet::new();
    let shadow = EnumShadow::default();
    let rctx = ResolutionCtx::module(&aliases, &table, &traits, &shadow);
    let mut diagnostics = Vec::new();
    let ty = resolve_type_expr(use_site, &rctx, &mut diagnostics);
    (ty, diagnostics)
}

fn applied(name: &str, args: Vec<Type>) -> Type {
    Type::Applied {
        name: name.to_string(),
        args,
    }
}

fn sref(name: &str) -> Type {
    Type::StructureRef(name.to_string())
}

fn messages(diagnostics: &[Diagnostic]) -> Vec<&str> {
    diagnostics.iter().map(|d| d.message.as_str()).collect()
}

// (a) A written default that resolves replaces the lowering: `L = List<T>`
// resolves to `List<T>` with `T` substituted, where the lowering alone would
// give `StructureRef("List")`.
#[test]
fn resolving_written_default_replaces_the_lowering() {
    let decls = vec![
        decl("T", None),
        decl("L", Some(named("List", vec![named("T", vec![])]))),
    ];
    let use_site = named("Holder", vec![named("Int", vec![])]);
    let (ty, diagnostics) = resolve_use("Holder", decls, &use_site);
    assert!(diagnostics.is_empty(), "{:?}", messages(&diagnostics));
    assert_eq!(
        ty,
        Some(applied(
            "Holder",
            vec![Type::Int, Type::List(Box::new(Type::Int))]
        ))
    );
}

// (b) A written default that does not resolve keeps the lowering, and the
// default's own diagnostics are discarded rather than reported at the use.
#[test]
fn unresolvable_written_default_keeps_the_lowering_silently() {
    let decls = vec![decl("T", None), decl("U", Some(named("Nope", vec![])))];
    let use_site = named("Holder", vec![named("Int", vec![])]);
    let (ty, diagnostics) = resolve_use("Holder", decls, &use_site);
    assert!(
        diagnostics.is_empty(),
        "an unresolved default pads silently: {:?}",
        messages(&diagnostics)
    );
    assert_eq!(ty, Some(applied("Holder", vec![Type::Int, sref("Nope")])));
}

// (c) A self-referential default `U = A<T>`: resolving it pads the inner `A<T>`
// with the lowering only, so its own `U` is `StructureRef("A")` and the
// resolution terminates.
#[test]
fn self_referential_written_default_is_padded_by_the_lowering() {
    let decls = vec![
        decl("T", None),
        decl("U", Some(named("A", vec![named("T", vec![])]))),
    ];
    let use_site = named("A", vec![named("Int", vec![])]);
    let (ty, diagnostics) = resolve_use("A", decls, &use_site);
    assert!(diagnostics.is_empty(), "{:?}", messages(&diagnostics));
    assert_eq!(
        ty,
        Some(applied(
            "A",
            vec![Type::Int, applied("A", vec![Type::Int, sref("A")])]
        ))
    );
}
