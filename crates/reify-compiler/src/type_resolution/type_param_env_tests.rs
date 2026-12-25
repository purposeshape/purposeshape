//! Type expressions resolved under a bound type-parameter environment
//! ([`ResolutionCtx::with_bound`]): an alias body being instantiated, whose own
//! parameters resolve through its binding Σ, with no use-site parameter visible.

use std::collections::HashSet;

use reify_core::{DiagnosticCode, DimensionVector, SourceSpan, Type};

use super::{
    EnumShadow, ResolutionCtx, TypeAliasRegistry, resolve_parameterized_builtin_type,
    resolve_type_alias_expr_to_dimension, resolve_type_expr,
};
use crate::parameterized_builtins::{PARAMETERIZED_BUILTIN_TYPES, ParamBuiltin, SlotKind};
use crate::type_args::{Sigma, TypeArity, TypeCtor, TypeCtorKind, bind_type_args};
use crate::type_ctor_table::TypeCtorTable;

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

/// An integer-literal type argument with a synthetic zero span.
fn int_literal(n: u32) -> reify_ast::TypeExpr {
    reify_ast::TypeExpr {
        kind: reify_ast::TypeExprKind::IntegerLiteral(n),
        span: SourceSpan::new(0, 0),
    }
}

/// `Q / Time` with a synthetic zero span.
fn q_per_time() -> reify_ast::TypeExpr {
    reify_ast::TypeExpr {
        kind: reify_ast::TypeExprKind::DimensionalOp {
            op: reify_ast::DimOp::Div,
            left: Box::new(named("Q", vec![])),
            right: Box::new(named("Time", vec![])),
        },
        span: SourceSpan::new(0, 0),
    }
}

/// One argument per slot of `row`: an integer literal for an IntLiteral
/// slot, `dimension` for a Dimension slot and `full_type` for the others.
fn args_for_row(row: &ParamBuiltin, full_type: &str, dimension: &str) -> Vec<reify_ast::TypeExpr> {
    row.slots
        .iter()
        .map(|kind| match kind {
            SlotKind::IntLiteral(_) => int_literal(3),
            SlotKind::Type | SlotKind::TypeWithoutDimParams => named(full_type, vec![]),
            SlotKind::Dimension => named(dimension, vec![]),
        })
        .collect()
}

/// Default-less type parameters named `names`.
fn params(names: &[&str]) -> Vec<reify_ir::TypeParam> {
    names
        .iter()
        .map(|name| reify_ir::TypeParam {
            name: name.to_string(),
            bounds: vec![],
            default: None,
        })
        .collect()
}

/// `params` bound to `args` by the one binder, as an alias use binds them.
fn sigma<'p>(params: &'p [reify_ir::TypeParam], args: Vec<Type>) -> Sigma<'p> {
    let ctor = TypeCtor {
        kind: TypeCtorKind::Alias,
        name: "Al",
    };
    bind_type_args(
        TypeArity::Declared(params),
        args,
        ctor,
        SourceSpan::empty(0),
    )
    .expect("the test binding gives one argument per parameter")
}

/// The names a test's module context resolves against: no alias, the given
/// structures, no trait and no enum shadow.
struct Names {
    aliases: TypeAliasRegistry,
    ctors: TypeCtorTable,
    traits: HashSet<String>,
    shadow: EnumShadow,
}

impl Names {
    fn new(structures: &[&str]) -> Self {
        Names {
            aliases: TypeAliasRegistry::new(),
            ctors: TypeCtorTable::of_structure_names(structures.iter().copied()),
            traits: HashSet::new(),
            shadow: EnumShadow::default(),
        }
    }

    /// A module context over these names, with no parameter in scope.
    fn ctx(&self) -> ResolutionCtx<'_> {
        ResolutionCtx::module(&self.aliases, &self.ctors, &self.traits, &self.shadow)
    }
}

#[test]
fn resolve_parameterized_builtin_type_in_alias_body_resolves_keyed_distinct_from_list() {
    // No entity name is in scope, the same empty names the alias-DFS pre-pass
    // resolves against. The inner type arg is supplied through the alias
    // body's binding instead: `Keyed<T>` with `T := Vent`.
    let names = Names::new(&[]);
    let use_site = names.ctx();
    let t = params(&["T"]);
    let binding = sigma(&t, vec![Type::StructureRef("Vent".into())]);
    let body = use_site.with_bound(&binding, SourceSpan::empty(0));
    let args = [named("T", vec![])];

    let mut diags = Vec::new();
    let keyed = resolve_parameterized_builtin_type(
        "Keyed",
        &args,
        &body,
        &mut diags,
        SourceSpan::new(0, 0),
    );
    assert_eq!(
        keyed,
        Some(Type::Keyed(Box::new(Type::StructureRef("Vent".into())))),
        "Keyed<T>[T:=Vent] in an alias body should resolve to the keyed-collection kind",
    );
    assert!(diags.is_empty(), "no diagnostics expected; got {:?}", diags);

    let mut list_diags = Vec::new();
    let list = resolve_parameterized_builtin_type(
        "List",
        &args,
        &body,
        &mut list_diags,
        SourceSpan::new(0, 0),
    );
    assert_eq!(
        list,
        Some(Type::List(Box::new(Type::StructureRef("Vent".into())))),
    );
    assert_ne!(
        keyed, list,
        "Keyed<Vent> must be distinct from List<Vent> in an alias body",
    );
}

/// Every row resolves its concrete spelling at the use site to what its
/// alias-body spelling (each non-literal slot a param bound to the concrete
/// arg's type) resolves to: a row that works in one place only reds.
#[test]
fn every_parameterized_builtin_row_resolves_alike_at_use_site_and_in_alias_body() {
    let names = Names::new(&[]);
    let rctx = names.ctx();
    for row in PARAMETERIZED_BUILTIN_TYPES {
        let concrete = args_for_row(row, "Real", "Length");
        let mut diags = Vec::new();
        let at_use_site = resolve_parameterized_builtin_type(
            row.name,
            &concrete,
            &rctx,
            &mut diags,
            SourceSpan::new(0, 0),
        );

        let mut param_names: Vec<String> = Vec::new();
        let mut bound: Vec<Type> = Vec::new();
        let body_args: Vec<_> = concrete
            .iter()
            .enumerate()
            .map(|(i, arg)| {
                if matches!(arg.kind, reify_ast::TypeExprKind::IntegerLiteral(_)) {
                    return arg.clone();
                }
                let param = format!("P{i}");
                let ty = resolve_type_expr(arg, &rctx, &mut diags)
                    .unwrap_or_else(|| panic!("`{}` slot {i}: {arg} must resolve", row.name));
                param_names.push(param.clone());
                bound.push(ty);
                named(&param, vec![])
            })
            .collect();
        let name_refs: Vec<&str> = param_names.iter().map(String::as_str).collect();
        let body_params = params(&name_refs);
        let binding = sigma(&body_params, bound);
        let in_alias_body = resolve_parameterized_builtin_type(
            row.name,
            &body_args,
            &rctx.with_bound(&binding, SourceSpan::empty(0)),
            &mut diags,
            SourceSpan::new(0, 0),
        );

        assert!(
            at_use_site.is_some(),
            "`{}` must resolve at the use site",
            row.name
        );
        assert_eq!(
            at_use_site, in_alias_body,
            "`{}`: the use site and the alias body disagree",
            row.name
        );
        assert!(
            diags.is_empty(),
            "`{}`: no diagnostics expected, got {diags:?}",
            row.name
        );
    }
}

/// In an alias body, a Dimension slot whose arg the alias binds to a use-site
/// type param classifies that param as the direct spelling does; a name the
/// alias does not bind is never read as a use-site param.
#[test]
fn alias_body_dimension_slot_classifies_a_bound_type_param() {
    let names = Names::new(&[]);
    let type_params: HashSet<String> = ["L".to_string(), "T".to_string()].into();
    let dim_params: HashSet<String> = ["L".to_string()].into();
    let rctx = names.ctx().with_type_params(&type_params, &dim_params);
    let use_span = SourceSpan::new(40, 44);
    let q = params(&["Q"]);
    let no_params = params(&[]);
    let dimension_rows = PARAMETERIZED_BUILTIN_TYPES
        .iter()
        .filter(|row| row.slots.contains(&SlotKind::Dimension));
    for row in dimension_rows {
        let mut use_site_diags = Vec::new();
        let direct = resolve_parameterized_builtin_type(
            row.name,
            &args_for_row(row, "Real", "L"),
            &rctx,
            &mut use_site_diags,
            SourceSpan::new(0, 0),
        );
        assert!(
            use_site_diags.is_empty(),
            "`{}<L>`: {use_site_diags:?}",
            row.name
        );
        let body_args = args_for_row(row, "Real", "Q");
        let in_body = |binding: &Sigma<'_>, args: &[reify_ast::TypeExpr]| {
            let mut diags = Vec::new();
            let ty = resolve_parameterized_builtin_type(
                row.name,
                args,
                &rctx.with_bound(binding, use_span),
                &mut diags,
                SourceSpan::new(0, 0),
            );
            (ty, diags)
        };

        // Bound to the dimension-kinded L: the ScalarParam form.
        let binding = sigma(&q, vec![Type::TypeParam("L".to_string())]);
        let (ty, diags) = in_body(&binding, &body_args);
        assert_eq!(
            ty, direct,
            "`{}`: Q := L must resolve like `{}<L>`",
            row.name, row.name
        );
        assert!(
            diags.is_empty(),
            "`{}`: Q := L must be clean, got {diags:?}",
            row.name
        );

        // Bound to L's ScalarParam form, as an outer alias that passed L
        // through its own dimension slot binds it: the same ScalarParam form.
        let binding = sigma(&q, vec![Type::ScalarParam("L".to_string())]);
        let (ty, diags) = in_body(&binding, &body_args);
        assert_eq!(
            ty, direct,
            "`{}`: Q := ScalarParam(L) must resolve like `{}<L>`",
            row.name, row.name
        );
        assert!(
            diags.is_empty(),
            "`{}`: Q := ScalarParam(L) must be clean, got {diags:?}",
            row.name
        );

        // Bound to the plain T: one DimParamKind naming T, at the use site.
        let binding = sigma(&q, vec![Type::TypeParam("T".to_string())]);
        let (ty, diags) = in_body(&binding, &body_args);
        assert_eq!(ty, Some(Type::Error), "`{}`: Q := T must poison", row.name);
        assert_eq!(
            diags.len(),
            1,
            "`{}`: one diagnostic expected, got {diags:?}",
            row.name
        );
        assert_eq!(diags[0].code, Some(DiagnosticCode::DimParamKind));
        assert!(
            diags[0].message.contains("'T'"),
            "got {:?}",
            diags[0].message
        );
        assert_eq!(
            diags[0].labels[0].span, use_span,
            "`{}`: label at the use site",
            row.name
        );

        // Hygiene: the body's own unbound `L` is not the use site's `L`.
        let binding = sigma(&no_params, vec![]);
        let (ty, diags) = in_body(&binding, &args_for_row(row, "Real", "L"));
        assert_ne!(
            ty, direct,
            "`{}`: the body captured the use site's `L`",
            row.name
        );
        assert!(
            !diags.is_empty(),
            "`{}`: an unbound body name must error",
            row.name
        );
    }
}

/// The one alias-to-dimension resolver reads a dimension the binding binds.
#[test]
fn resolve_type_alias_expr_to_dimension_reads_the_alias_body_binding() {
    let names = Names::new(&[]);
    let ctx = names.ctx();
    let q = params(&["Q"]);
    let binding = sigma(
        &q,
        vec![Type::Scalar {
            dimension: DimensionVector::LENGTH,
        }],
    );

    let mut diags = Vec::new();
    let bound = resolve_type_alias_expr_to_dimension(
        &q_per_time(),
        &ctx.with_bound(&binding, SourceSpan::empty(0)),
        &mut diags,
    );
    assert_eq!(
        bound,
        Some(DimensionVector::LENGTH.div(&DimensionVector::TIME))
    );
    assert!(diags.is_empty(), "no diagnostics expected, got {diags:?}");

    let mut diags = Vec::new();
    let unbound = resolve_type_alias_expr_to_dimension(&q_per_time(), &ctx, &mut diags);
    assert_eq!(unbound, None);
    assert!(
        diags
            .iter()
            .any(|d| d.message.contains("cannot resolve 'Q'")),
        "expected the unresolved-dimension error, got {diags:?}"
    );
}

#[test]
fn with_bound_resolves_the_binding_and_hides_the_use_site_parameters() {
    let names = Names::new(&[]);
    let t: HashSet<String> = ["T".to_string()].into();
    let use_site = names.ctx().with_plain_type_params(&t);
    let u = params(&["U"]);
    let binding = sigma(&u, vec![Type::Int]);
    let body = use_site.with_bound(&binding, SourceSpan::empty(0));

    let mut diags = Vec::new();
    assert_eq!(
        resolve_type_expr(&named("U", vec![]), &body, &mut diags),
        Some(Type::Int),
        "the body's own parameter resolves to its binding"
    );
    assert_eq!(
        resolve_type_expr(&named("T", vec![]), &body, &mut diags),
        None,
        "a use-site parameter is invisible inside the body"
    );
    assert!(diags.is_empty(), "no diagnostics expected, got {diags:?}");

    // Control: at the use site itself, `T` is its type parameter.
    assert_eq!(
        resolve_type_expr(&named("T", vec![]), &use_site, &mut diags),
        Some(Type::TypeParam("T".to_string()))
    );
}

#[test]
fn a_bound_parameter_given_type_arguments_is_one_arity_error() {
    let names = Names::new(&[]);
    let u = params(&["U"]);
    let binding = sigma(&u, vec![Type::Int]);
    let use_span = SourceSpan::new(10, 17);
    let body = names.ctx().with_bound(&binding, use_span);

    let mut diags = Vec::new();
    let ty = resolve_type_expr(&named("U", vec![named("Int", vec![])]), &body, &mut diags);
    assert_eq!(ty, Some(Type::Error), "an arity error poisons the type");
    let [diagnostic] = diags.as_slice() else {
        panic!("expected exactly one diagnostic, got {diags:?}");
    };
    assert_eq!(diagnostic.code, Some(DiagnosticCode::TypeArgArity));
    assert!(
        diagnostic.message.contains("type parameter 'U'"),
        "got {:?}",
        diagnostic.message
    );
    assert_eq!(
        diagnostic.labels[0].span, use_span,
        "labelled at the use site"
    );
}

#[test]
fn a_body_diagnostic_is_anchored_at_the_use_site() {
    let names = Names::new(&[]);
    let no_params = params(&[]);
    let binding = sigma(&no_params, vec![]);
    let own_span = SourceSpan::new(3, 9);
    let use_span = SourceSpan::new(40, 44);
    let bare_scalar = named_at("Scalar", vec![], own_span);

    let mut diags = Vec::new();
    let ty = resolve_type_expr(
        &bare_scalar,
        &names.ctx().with_bound(&binding, use_span),
        &mut diags,
    );
    assert_eq!(ty, Some(Type::Error));
    let [diagnostic] = diags.as_slice() else {
        panic!("expected exactly one diagnostic, got {diags:?}");
    };
    assert_eq!(diagnostic.code, Some(DiagnosticCode::BareScalarType));
    assert_eq!(
        diagnostic.labels[0].span, use_span,
        "anchored at the use site"
    );

    // Outside an alias body the label is the expression's own span.
    let mut diags = Vec::new();
    resolve_type_expr(&bare_scalar, &names.ctx(), &mut diags);
    let [diagnostic] = diags.as_slice() else {
        panic!("expected exactly one diagnostic, got {diags:?}");
    };
    assert_eq!(diagnostic.labels[0].span, own_span);
}

#[test]
fn a_dimensional_body_resolves_under_its_binding() {
    let names = Names::new(&[]);
    let q = params(&["Q"]);
    let binding = sigma(
        &q,
        vec![Type::Scalar {
            dimension: DimensionVector::LENGTH,
        }],
    );

    let mut diags = Vec::new();
    let ty = resolve_type_expr(
        &q_per_time(),
        &names.ctx().with_bound(&binding, SourceSpan::empty(0)),
        &mut diags,
    );
    assert_eq!(
        ty,
        Some(Type::Scalar {
            dimension: DimensionVector::LENGTH.div(&DimensionVector::TIME),
        })
    );
    assert!(diags.is_empty(), "no diagnostics expected, got {diags:?}");

    // Unbound, `Q` names no dimension.
    let unbound = resolve_type_expr(&q_per_time(), &names.ctx(), &mut Vec::new());
    assert_eq!(unbound, None);
}

#[test]
fn a_range_slot_under_a_binding_strips_the_use_site_dimension_kinds() {
    let names = Names::new(&[]);
    let type_params: HashSet<String> = ["L".to_string()].into();
    let dim_params: HashSet<String> = ["L".to_string()].into();
    let use_site = names.ctx().with_type_params(&type_params, &dim_params);
    let q = params(&["Q"]);
    let binding = sigma(&q, vec![Type::TypeParam("L".to_string())]);
    let body = use_site.with_bound(&binding, SourceSpan::empty(0));

    // A dimension slot reads the use site's dimension kinds.
    let mut diags = Vec::new();
    let vector = resolve_type_expr(
        &named("Vector3", vec![named("Q", vec![])]),
        &body,
        &mut diags,
    );
    assert_eq!(vector, Some(Type::vec3(Type::ScalarParam("L".to_string()))));
    assert!(diags.is_empty(), "no diagnostics expected, got {diags:?}");

    // A Range slot strips them, in the body as at the use site.
    let range_of = |dimension: &str| {
        named(
            "Range",
            vec![named("Scalar", vec![named(dimension, vec![])])],
        )
    };
    let mut direct_diags = Vec::new();
    let direct = resolve_type_expr(&range_of("L"), &use_site, &mut direct_diags);
    let mut body_diags = Vec::new();
    let in_body = resolve_type_expr(&range_of("Q"), &body, &mut body_diags);
    assert_eq!(
        in_body, direct,
        "the body's Range slot must resolve as the direct one"
    );
    for (path, diags) in [("direct", &direct_diags), ("body", &body_diags)] {
        let [diagnostic] = diags.as_slice() else {
            panic!("{path}: expected exactly one diagnostic, got {diags:?}");
        };
        assert_eq!(
            diagnostic.code,
            Some(DiagnosticCode::DimParamKind),
            "{path}"
        );
        assert!(
            diagnostic.message.contains("'L'"),
            "{path}: got {:?}",
            diagnostic.message
        );
    }
}
