//! A written type-parameter list lowered by `lower_type_params`, the full
//! lowering: each default resolves as the same type written in an annotation
//! would, with only the earlier sibling parameters in scope, and a default
//! naming nothing is one coded error at the default, never a guessed
//! `StructureRef`.

use std::collections::HashSet;

use reify_core::{Diagnostic, DiagnosticCode, Severity, SourceSpan, Type};

use super::{
    EnumFallback, EnumShadow, EnumTable, ResolutionCtx, TypeAliasEntry, TypeAliasRegistry,
    lower_type_params, provisional_type_params,
};
use crate::type_ctor_table::{CtorTypeParams, TypeCtorTable};

/// `name<args>` at `span`.
fn named_at(name: &str, args: Vec<reify_ast::TypeExpr>, span: SourceSpan) -> reify_ast::TypeExpr {
    reify_ast::TypeExpr {
        kind: reify_ast::TypeExprKind::Named {
            name: name.to_string(),
            type_args: args,
        },
        span,
    }
}

/// `name<args>` with a synthetic zero span.
fn named(name: &str, args: Vec<reify_ast::TypeExpr>) -> reify_ast::TypeExpr {
    named_at(name, args, SourceSpan::new(0, 0))
}

/// A bare `name` with a synthetic zero span.
fn bare(name: &str) -> reify_ast::TypeExpr {
    named(name, vec![])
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

/// A non-parametric alias `name = Length` declared at `span`.
fn alias_entry(name: &str, span: SourceSpan) -> TypeAliasEntry {
    TypeAliasEntry {
        name: name.to_string(),
        resolved_type: Some(Type::length()),
        type_params: vec![],
        type_expr: None,
        body_scope: None,
        body_enums: None,
        is_pub: false,
        span,
        content_hash: reify_core::ContentHash::of_str(name),
        module: None,
    }
}

/// The module every test lowers in: one structure `S`, one trait `Shape`, a
/// non-parametric alias `L = Length`, and a non-generic enum `E` reached only
/// through the enum fallback.
struct Module {
    aliases: TypeAliasRegistry,
    ctors: TypeCtorTable,
    traits: HashSet<String>,
    shadow: EnumShadow,
    fallback: EnumFallback,
}

impl Module {
    fn new() -> Self {
        let mut aliases = TypeAliasRegistry::new();
        aliases
            .register(alias_entry("L", SourceSpan::new(0, 0)))
            .unwrap_or_else(|_| panic!("fresh registry: L must not already be registered"));
        Module {
            aliases,
            ctors: TypeCtorTable::new(
                [("S".to_string(), CtorTypeParams::Compiled(Vec::new()))],
                [],
            ),
            traits: HashSet::from(["Shape".to_string()]),
            shadow: EnumShadow::default(),
            fallback: EnumFallback::of(&EnumTable::all_nameable(vec![reify_ir::EnumDef {
                module: reify_core::ModulePath::single("test"),
                name: "E".to_string(),
                variants: vec!["V".into()],
                doc: None,
                type_params: vec![],
                is_pub: false,
            }])),
        }
    }

    /// `decls` lowered under this module's context, with the diagnostics raised.
    fn lower(
        &self,
        decls: &[reify_ast::TypeParamDecl],
    ) -> (Vec<reify_ir::TypeParam>, Vec<Diagnostic>) {
        self.with_ctx(|rctx| {
            let mut diagnostics = Vec::new();
            (
                lower_type_params(decls, rctx, &mut diagnostics),
                diagnostics,
            )
        })
    }

    /// `f` applied to this module's context (enum fallback installed).
    fn with_ctx<R>(&self, f: impl FnOnce(&ResolutionCtx) -> R) -> R {
        let rctx = ResolutionCtx::module(&self.aliases, &self.ctors, &self.traits, &self.shadow)
            .with_enum_fallback(&self.fallback);
        f(&rctx)
    }
}

/// The lowered defaults of `decls`, in declaration order, and the diagnostics.
fn lowered_defaults(decls: &[reify_ast::TypeParamDecl]) -> (Vec<Option<Type>>, Vec<Diagnostic>) {
    let (params, diagnostics) = Module::new().lower(decls);
    (params.into_iter().map(|p| p.default).collect(), diagnostics)
}

fn messages(diagnostics: &[Diagnostic]) -> Vec<&str> {
    diagnostics.iter().map(|d| d.message.as_str()).collect()
}

fn errors(diagnostics: &[Diagnostic]) -> Vec<&Diagnostic> {
    diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .collect()
}

/// Asserts `decls`' parameter `index` is the unknown-name result: one coded
/// `UnresolvedType` error and a `Type::Error` default.
fn assert_unknown_name(decls: &[reify_ast::TypeParamDecl], index: usize, why: &str) {
    let (defaults, diagnostics) = lowered_defaults(decls);
    assert_eq!(defaults[index], Some(Type::Error), "{why}");
    let errors = errors(&diagnostics);
    assert_eq!(errors.len(), 1, "{why}: {:?}", messages(&diagnostics));
    assert_eq!(
        errors[0].code,
        Some(DiagnosticCode::UnresolvedType),
        "{why}: {:?}",
        messages(&diagnostics)
    );
}

// (a) A builtin default lowers to the builtin.
#[test]
fn builtin_default_is_the_builtin() {
    let (defaults, diagnostics) = lowered_defaults(&[decl("T", Some(bare("Int")))]);
    assert!(diagnostics.is_empty(), "{:?}", messages(&diagnostics));
    assert_eq!(defaults, vec![Some(Type::Int)]);
}

// (b) A non-parametric alias default is the alias's resolved type.
#[test]
fn alias_default_is_the_aliased_type() {
    let (defaults, diagnostics) = lowered_defaults(&[decl("T", Some(bare("L")))]);
    assert!(diagnostics.is_empty(), "{:?}", messages(&diagnostics));
    assert_eq!(defaults, vec![Some(Type::length())]);
}

// (c) A trait default is the trait object.
#[test]
fn trait_default_is_the_trait_object() {
    let (defaults, diagnostics) = lowered_defaults(&[decl("T", Some(bare("Shape")))]);
    assert!(diagnostics.is_empty(), "{:?}", messages(&diagnostics));
    assert_eq!(defaults, vec![Some(Type::TraitObject("Shape".to_string()))]);
}

// (d) A bare enum default resolves through the enum fallback.
#[test]
fn enum_default_resolves_through_the_fallback() {
    let (defaults, diagnostics) = lowered_defaults(&[decl("T", Some(bare("E")))]);
    assert!(diagnostics.is_empty(), "{:?}", messages(&diagnostics));
    assert_eq!(
        defaults,
        vec![Some(reify_test_support::test_enum_type("E"))]
    );
}

// (e) A structure default is the structure reference.
#[test]
fn structure_default_is_the_structure_ref() {
    let (defaults, diagnostics) = lowered_defaults(&[decl("T", Some(bare("S")))]);
    assert!(diagnostics.is_empty(), "{:?}", messages(&diagnostics));
    assert_eq!(defaults, vec![Some(Type::StructureRef("S".to_string()))]);
}

// (f) An applied default keeps its arguments, an earlier sibling among them.
#[test]
fn applied_default_keeps_its_arguments() {
    let (defaults, diagnostics) =
        lowered_defaults(&[decl("T", Some(named("Option", vec![bare("Length")])))]);
    assert!(diagnostics.is_empty(), "{:?}", messages(&diagnostics));
    assert_eq!(defaults, vec![Some(Type::Option(Box::new(Type::length())))]);

    let (defaults, diagnostics) = lowered_defaults(&[
        decl("A", None),
        decl("B", Some(named("List", vec![bare("A")]))),
    ]);
    assert!(diagnostics.is_empty(), "{:?}", messages(&diagnostics));
    assert_eq!(
        defaults,
        vec![
            None,
            Some(Type::List(Box::new(Type::TypeParam("A".to_string()))))
        ]
    );
}

// (g) An earlier sibling is a type parameter; the parameter's own name and a
// later sibling are not in scope, so with no other binding they name nothing.
#[test]
fn only_earlier_siblings_are_in_scope() {
    let (defaults, diagnostics) = lowered_defaults(&[decl("A", None), decl("B", Some(bare("A")))]);
    assert!(diagnostics.is_empty(), "{:?}", messages(&diagnostics));
    assert_eq!(defaults, vec![None, Some(Type::TypeParam("A".to_string()))]);

    assert_unknown_name(
        &[decl("A", Some(bare("A")))],
        0,
        "a parameter's own name is not in scope for its default",
    );
    assert_unknown_name(
        &[decl("A", Some(bare("B"))), decl("B", None)],
        0,
        "a later sibling is not in scope for an earlier default",
    );
}

// (g2) An earlier sibling keeps its kind: a `Dimension`-bounded sibling is
// dimension-kinded in its later siblings' defaults, so `<Q: Dimension,
// T = Scalar<Q>>` lowers T's default to what the annotation `Scalar<Q>` lowers
// to with Q dimension-kinded, with no diagnostic.
#[test]
fn a_dimension_kinded_earlier_sibling_stays_dimension_kinded() {
    let scalar_q = || named("Scalar", vec![bare("Q")]);
    let q = reify_ast::TypeParamDecl {
        bounds: vec!["Dimension".to_string()],
        ..decl("Q", None)
    };
    let module = Module::new();
    let (params, diagnostics) = module.lower(&[q, decl("T", Some(scalar_q()))]);
    assert!(diagnostics.is_empty(), "{:?}", messages(&diagnostics));
    let names = HashSet::from(["Q".to_string()]);
    let annotation = module.with_ctx(|rctx| {
        let mut diagnostics = Vec::new();
        let ty = super::resolve_type_expr(
            &scalar_q(),
            &rctx.with_type_params(&names, &names),
            &mut diagnostics,
        );
        assert!(diagnostics.is_empty(), "{:?}", messages(&diagnostics));
        ty
    });
    assert!(annotation.is_some(), "the annotation `Scalar<Q>` resolves");
    assert_eq!(params[1].default, annotation);
}

// (h) A default naming nothing is one coded error at the default, lowered to
// `Type::Error`.
#[test]
fn unknown_name_is_one_coded_error_at_the_default() {
    let span = SourceSpan::new(10, 14);
    let (defaults, diagnostics) =
        lowered_defaults(&[decl("T", Some(named_at("Nope", vec![], span)))]);
    assert_eq!(defaults, vec![Some(Type::Error)]);
    assert_eq!(diagnostics.len(), 1, "{:?}", messages(&diagnostics));
    let diagnostic = &diagnostics[0];
    assert_eq!(diagnostic.severity, Severity::Error);
    assert_eq!(diagnostic.code, Some(DiagnosticCode::UnresolvedType));
    assert!(
        diagnostic.message.contains("'T'") && diagnostic.message.contains("Nope"),
        "the message names the parameter and the written default: {:?}",
        diagnostic.message
    );
    assert_eq!(
        diagnostic.labels.first().map(|l| l.span),
        Some(span),
        "the primary label is the written default"
    );
}

// (i) An unknown name nested in an applied default is one error, and the
// default carries `Type::Error`, never a `StructureRef`.
#[test]
fn unknown_name_nested_in_an_applied_default_is_one_error() {
    let (defaults, diagnostics) =
        lowered_defaults(&[decl("T", Some(named("List", vec![bare("Nope")])))]);
    assert_eq!(
        errors(&diagnostics).len(),
        1,
        "{:?}",
        messages(&diagnostics)
    );
    let default = defaults[0].clone().expect("the default is lowered");
    assert!(
        default.any_descendant(&Type::is_error)
            && !default.any_descendant(&|t| matches!(t, Type::StructureRef(_))),
        "the default carries Type::Error and no StructureRef: {default:?}"
    );
}

// (j) A qualified associated-type default is not resolved here: `None`, silently.
#[test]
fn qualified_assoc_default_is_deferred() {
    let span = SourceSpan::new(0, 0);
    let qualified = reify_ast::TypeExpr {
        kind: reify_ast::TypeExprKind::QualifiedAssoc {
            base: Box::new(bare("Beam")),
            trait_name: None,
            member: "Material".into(),
        },
        span,
    };
    let (defaults, diagnostics) = lowered_defaults(&[decl("T", Some(qualified))]);
    assert!(diagnostics.is_empty(), "{:?}", messages(&diagnostics));
    assert_eq!(defaults, vec![None]);
}

// (k) The caller's type parameters do not leak into a default.
#[test]
fn callers_type_params_do_not_leak_into_a_default() {
    let module = Module::new();
    let decls = [decl("T", Some(bare("U")))];
    let caller_params = HashSet::from(["U".to_string()]);
    let (params, diagnostics) = module.with_ctx(|rctx| {
        let mut diagnostics = Vec::new();
        let params = lower_type_params(
            &decls,
            &rctx.with_plain_type_params(&caller_params),
            &mut diagnostics,
        );
        (params, diagnostics)
    });
    assert_eq!(params[0].default, Some(Type::Error));
    let errors = errors(&diagnostics);
    assert_eq!(errors.len(), 1, "{:?}", messages(&diagnostics));
    assert_eq!(errors[0].code, Some(DiagnosticCode::UnresolvedType));
}

// (l) Bounds lower as the provisional lowering lowers them.
#[test]
fn bounds_lower_to_trait_bounds() {
    let decls = [reify_ast::TypeParamDecl {
        bounds: vec!["Rigid".to_string()],
        ..decl("T", None)
    }];
    let (params, diagnostics) = Module::new().lower(&decls);
    assert!(diagnostics.is_empty(), "{:?}", messages(&diagnostics));
    assert_eq!(params.len(), 1);
    assert_eq!(params[0].name, "T");
    assert_eq!(
        params[0]
            .bounds
            .iter()
            .map(|b| b.trait_ref.name.as_str())
            .collect::<Vec<_>>(),
        vec!["Rigid"]
    );
    assert_eq!(
        params[0].bounds,
        provisional_type_params(&decls, &ResolutionCtx::empty())[0].bounds
    );
}

// The provisional lowering, used before a module's entity names are bound,
// names an EARLIER sibling as a type parameter too. The parameter's own name
// and a later sibling keep its `StructureRef` answer.
#[test]
fn provisional_lowering_names_an_earlier_sibling_as_a_type_param() {
    let provisional = |decls: &[reify_ast::TypeParamDecl]| {
        provisional_type_params(decls, &ResolutionCtx::empty())
            .into_iter()
            .map(|p| p.default)
            .collect::<Vec<_>>()
    };
    assert_eq!(
        provisional(&[decl("A", None), decl("B", Some(bare("A")))]),
        vec![None, Some(Type::TypeParam("A".to_string()))],
    );
    assert_eq!(
        provisional(&[decl("A", Some(bare("B"))), decl("B", None)]),
        vec![Some(Type::StructureRef("B".to_string())), None],
        "a later sibling is not in scope"
    );
    assert_eq!(
        provisional(&[decl("A", Some(bare("A")))]),
        vec![Some(Type::StructureRef("A".to_string()))],
        "a parameter's own name is not in scope"
    );
}

/// A one-parameter head `<T = default>`, as the type_param_defaults phase
/// writes an alias's head back.
fn head(default: Type) -> Vec<reify_ir::TypeParam> {
    vec![reify_ir::TypeParam {
        name: "T".to_string(),
        bounds: vec![],
        default: Some(default),
    }]
}

// The phase's write-back replaces the head of the declaration registered at
// that span only: a duplicate declaration of the name (another span) leaves
// the registered entry's head untouched.
#[test]
fn set_declared_type_params_replaces_only_the_registered_declaration() {
    let (registered, duplicate) = (SourceSpan::new(10, 20), SourceSpan::new(30, 40));
    let mut aliases = TypeAliasRegistry::new();
    aliases
        .register(alias_entry("P", registered))
        .unwrap_or_else(|_| panic!("fresh registry: P must not already be registered"));
    let head_of = |aliases: &TypeAliasRegistry| {
        aliases
            .lookup("P")
            .expect("P is registered")
            .type_params
            .clone()
    };

    aliases.set_declared_type_params("P", duplicate, head(Type::Int));
    assert_eq!(
        head_of(&aliases),
        vec![],
        "a duplicate declaration's head is not written over the registered one"
    );

    aliases.set_declared_type_params("P", registered, head(Type::Int));
    assert_eq!(head_of(&aliases), head(Type::Int));
}

// A prelude-seeded alias is not this module's declaration, so its head is
// never replaced, even at its own span.
#[test]
fn set_declared_type_params_leaves_a_prelude_seed_untouched() {
    let span = SourceSpan::new(10, 20);
    let mut aliases = TypeAliasRegistry::new();
    aliases
        .register_as_prelude_seed(alias_entry("P", span))
        .unwrap_or_else(|_| panic!("fresh registry: P must not already be registered"));

    aliases.set_declared_type_params("P", span, head(Type::Int));
    assert_eq!(
        aliases.lookup("P").expect("P is seeded").type_params,
        vec![],
        "a prelude seed's head is left as seeded"
    );
}
