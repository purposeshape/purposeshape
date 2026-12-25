//! Unit tests for the one type-argument binder (PRD
//! docs/prds/v0_6/generic-instantiation-and-call-binding.md §6.1, D3).

use super::*;

fn param(name: &str) -> TypeParam {
    TypeParam {
        name: name.to_string(),
        bounds: vec![],
        default: None,
    }
}

fn defaulted(name: &str, default: Type) -> TypeParam {
    TypeParam {
        name: name.to_string(),
        bounds: vec![],
        default: Some(default),
    }
}

fn sref(name: &str) -> Type {
    Type::StructureRef(name.to_string())
}

fn span() -> SourceSpan {
    SourceSpan::new(7, 19)
}

fn ctor(kind: TypeCtorKind, name: &str) -> TypeCtor<'_> {
    TypeCtor { kind, name }
}

/// `Holder<U, T = Steel>`: one required, two total.
fn holder_params() -> Vec<TypeParam> {
    vec![param("U"), defaulted("T", sref("Steel"))]
}

// --- (a) TypeArity -----------------------------------------------------------

#[test]
fn fixed_arity_total_and_required_are_n() {
    for n in [0, 1, 3] {
        let arity = TypeArity::Fixed(n);
        assert_eq!(arity.total(), n);
        assert_eq!(arity.required(), n);
    }
}

#[test]
fn declared_arity_with_trailing_default_requires_the_prefix() {
    let params = holder_params();
    let arity = TypeArity::Declared(&params);
    assert_eq!(arity.total(), 2);
    assert_eq!(arity.required(), 1);
}

#[test]
fn declared_arity_all_defaulted_requires_none() {
    let params = vec![defaulted("A", Type::Int), defaulted("B", Type::Bool)];
    let arity = TypeArity::Declared(&params);
    assert_eq!(arity.total(), 2);
    assert_eq!(arity.required(), 0);
}

#[test]
fn declared_arity_default_before_a_non_default_requires_through_the_last_non_default() {
    // `<A = X, B>`: A's default can never be used positionally, so both are required.
    let params = vec![defaulted("A", sref("X")), param("B")];
    let arity = TypeArity::Declared(&params);
    assert_eq!(arity.total(), 2);
    assert_eq!(arity.required(), 2);
}

// --- (b) padding ---------------------------------------------------------------

#[test]
fn bind_pads_trailing_defaults_in_declaration_order() {
    let params = holder_params();
    let sigma = bind_type_args(
        TypeArity::Declared(&params),
        vec![sref("Bolt")],
        ctor(TypeCtorKind::Structure, "Holder"),
        span(),
    )
    .expect("one of 1..=2 args binds");
    assert_eq!(sigma.args(), &[sref("Bolt"), sref("Steel")]);
}

#[test]
fn bind_written_in_full_equals_bind_padded() {
    let params = holder_params();
    let padded = bind_type_args(
        TypeArity::Declared(&params),
        vec![sref("Bolt")],
        ctor(TypeCtorKind::Structure, "Holder"),
        span(),
    )
    .expect("padded binds");
    let full = bind_type_args(
        TypeArity::Declared(&params),
        vec![sref("Bolt"), sref("Steel")],
        ctor(TypeCtorKind::Structure, "Holder"),
        span(),
    )
    .expect("full binds");
    assert_eq!(padded.args().to_vec(), full.args().to_vec());
}

#[test]
fn bind_accepts_every_count_in_required_to_total() {
    let params = vec![
        param("A"),
        defaulted("B", Type::Int),
        defaulted("C", Type::Bool),
    ];
    for got in 1..=3 {
        let args = vec![Type::String; got];
        let sigma = bind_type_args(
            TypeArity::Declared(&params),
            args,
            ctor(TypeCtorKind::Structure, "Triple"),
            span(),
        )
        .unwrap_or_else(|d| panic!("{got} args must bind, got {}", d.message));
        assert_eq!(sigma.args().len(), 3, "padded to total for got={got}");
    }
}

// --- (c) defaults that name earlier positions ------------------------------------

#[test]
fn bind_substitutes_earlier_positions_into_a_nested_default() {
    // `<A = Length, B = Option<A>>` with zero args: B is Option<Length>.
    let params = vec![
        defaulted("A", Type::length()),
        defaulted(
            "B",
            Type::Option(Box::new(Type::TypeParam("A".to_string()))),
        ),
    ];
    let sigma = bind_type_args(
        TypeArity::Declared(&params),
        vec![],
        ctor(TypeCtorKind::Enum, "Pair"),
        span(),
    )
    .expect("all defaulted binds with zero args");
    assert_eq!(
        sigma.args(),
        &[Type::length(), Type::Option(Box::new(Type::length()))]
    );
}

#[test]
fn bind_substitutes_a_written_earlier_position_into_a_nested_default() {
    let params = vec![
        param("A"),
        defaulted("B", Type::List(Box::new(Type::TypeParam("A".to_string())))),
    ];
    let sigma = bind_type_args(
        TypeArity::Declared(&params),
        vec![sref("Bolt")],
        ctor(TypeCtorKind::Structure, "Box2"),
        span(),
    )
    .expect("binds");
    assert_eq!(
        sigma.args(),
        &[sref("Bolt"), Type::List(Box::new(sref("Bolt")))]
    );
}

#[test]
fn bind_fills_a_whole_default_naming_an_earlier_sibling_with_its_bound_arg() {
    // Both lowerings name an earlier sibling in a default as a type parameter, so
    // the binder fills it from the earlier position's bound argument.
    let params = vec![param("A"), defaulted("B", Type::TypeParam("A".to_string()))];
    let sigma = bind_type_args(
        TypeArity::Declared(&params),
        vec![Type::Int],
        ctor(TypeCtorKind::Structure, "Twin"),
        span(),
    )
    .expect("binds");
    assert_eq!(sigma.args(), &[Type::Int, Type::Int]);
}

#[test]
fn bind_does_not_read_a_structure_ref_default_as_a_sibling() {
    // A `StructureRef` default names a structure, even one that shares an earlier
    // parameter's name: it is filled unchanged, never from that parameter.
    let params = vec![param("A"), defaulted("B", sref("A"))];
    let sigma = bind_type_args(
        TypeArity::Declared(&params),
        vec![Type::Int],
        ctor(TypeCtorKind::Structure, "Twin"),
        span(),
    )
    .expect("binds");
    assert_eq!(sigma.args(), &[Type::Int, sref("A")]);
}

// --- (d) too few / too many -----------------------------------------------------------

#[test]
fn bind_too_many_is_a_coded_range_arity_error() {
    let params = holder_params();
    let err = bind_type_args(
        TypeArity::Declared(&params),
        vec![sref("Bolt"), sref("Steel"), sref("Steel")],
        ctor(TypeCtorKind::Structure, "Holder"),
        span(),
    )
    .expect_err("3 args to a 1..=2 structure is an error");
    assert_eq!(err.code, Some(DiagnosticCode::TypeArgArity));
    assert_eq!(
        err.message,
        "E_TYPE_ARG_ARITY: structure 'Holder' expects 1 to 2 type argument(s), got 3"
    );
    let label = err.labels.first().expect("a primary label");
    assert_eq!(label.message, "'Holder' declares 2 type parameter(s)");
    assert_eq!(label.span, span());
}

#[test]
fn bind_too_few_is_a_coded_arity_error() {
    let params = holder_params();
    let err = bind_type_args(
        TypeArity::Declared(&params),
        vec![],
        ctor(TypeCtorKind::Structure, "Holder"),
        span(),
    )
    .expect_err("0 args to a 1..=2 structure is an error");
    assert_eq!(err.code, Some(DiagnosticCode::TypeArgArity));
    assert_eq!(
        err.message,
        "E_TYPE_ARG_ARITY: structure 'Holder' expects 1 to 2 type argument(s), got 0"
    );
}

#[test]
fn bind_exact_arity_renders_a_single_count() {
    let params = vec![param("T")];
    let err = bind_type_args(
        TypeArity::Declared(&params),
        vec![Type::Int, Type::Int],
        ctor(TypeCtorKind::Alias, "P"),
        span(),
    )
    .expect_err("2 args to a 1-param alias is an error");
    assert_eq!(err.code, Some(DiagnosticCode::TypeArgArity));
    assert_eq!(
        err.message,
        "E_TYPE_ARG_ARITY: type alias 'P' expects 1 type argument(s), got 2"
    );
    assert_eq!(
        err.labels.first().map(|l| l.message.as_str()),
        Some("'P' declares 1 type parameter(s)")
    );
}

// --- (e) each kind renders ----------------------------------------------------------------

#[test]
fn enum_kind_renders_enum() {
    let params = vec![param("T")];
    let err = bind_type_args(
        TypeArity::Declared(&params),
        vec![Type::Int, Type::Int],
        ctor(TypeCtorKind::Enum, "Ge"),
        span(),
    )
    .expect_err("error");
    assert_eq!(
        err.message,
        "E_TYPE_ARG_ARITY: enum 'Ge' expects 1 type argument(s), got 2"
    );
}

#[test]
fn builtin_kind_renders_builtin_type() {
    let err = check_type_arity(
        &TypeArity::Fixed(0),
        1,
        ctor(TypeCtorKind::Builtin, "Int"),
        span(),
    )
    .expect_err("Int takes no type arguments");
    assert_eq!(err.code, Some(DiagnosticCode::TypeArgArity));
    assert_eq!(
        err.message,
        "E_TYPE_ARG_ARITY: builtin type 'Int' expects 0 type argument(s), got 1"
    );
    assert_eq!(
        err.labels.first().map(|l| l.message.as_str()),
        Some("'Int' declares 0 type parameter(s)")
    );
}

#[test]
fn type_param_kind_renders_type_parameter() {
    let err = check_type_arity(
        &TypeArity::Fixed(0),
        1,
        ctor(TypeCtorKind::TypeParam, "T"),
        span(),
    )
    .expect_err("a type parameter takes no type arguments");
    assert_eq!(
        err.message,
        "E_TYPE_ARG_ARITY: type parameter 'T' expects 0 type argument(s), got 1"
    );
}

// --- (f) trait ----------------------------------------------------------------------------

#[test]
fn trait_kind_is_type_arg_on_trait_with_the_same_shape() {
    let err = check_type_arity(
        &TypeArity::Fixed(0),
        2,
        ctor(TypeCtorKind::Trait, "SpecLike"),
        span(),
    )
    .expect_err("trait type arguments are rejected");
    assert_eq!(err.code, Some(DiagnosticCode::TypeArgOnTrait));
    assert_eq!(
        err.message,
        "E_TYPE_ARG_ON_TRAIT: trait 'SpecLike' expects 0 type argument(s), got 2; \
         trait type arguments are not yet supported (#5024)"
    );
    let label = err.labels.first().expect("a primary label");
    assert_eq!(label.message, "'SpecLike' declares 0 type parameter(s)");
    assert_eq!(label.span, span());
}

// --- (g) check_type_arity ---------------------------------------------------------------------

#[test]
fn check_type_arity_fixed_mismatch_has_the_bind_shape() {
    let err = check_type_arity(
        &TypeArity::Fixed(1),
        2,
        ctor(TypeCtorKind::Builtin, "List"),
        span(),
    )
    .expect_err("List takes one type argument");
    assert_eq!(err.code, Some(DiagnosticCode::TypeArgArity));
    assert_eq!(
        err.message,
        "E_TYPE_ARG_ARITY: builtin type 'List' expects 1 type argument(s), got 2"
    );
}

#[test]
fn check_type_arity_fixed_match_is_ok() {
    assert!(
        check_type_arity(
            &TypeArity::Fixed(3),
            3,
            ctor(TypeCtorKind::Builtin, "Tensor"),
            span(),
        )
        .is_ok()
    );
}

// --- (h) Sigma ----------------------------------------------------------------------------------

#[test]
fn sigma_get_reads_a_declared_position_by_name() {
    let params = holder_params();
    let sigma = bind_type_args(
        TypeArity::Declared(&params),
        vec![sref("Bolt")],
        ctor(TypeCtorKind::Structure, "Holder"),
        span(),
    )
    .expect("binds");
    assert_eq!(sigma.get("U"), Some(&sref("Bolt")));
    assert_eq!(sigma.get("T"), Some(&sref("Steel")));
    assert_eq!(sigma.get("Nope"), None);
}

#[test]
fn sigma_get_is_none_for_a_fixed_arity() {
    let sigma = bind_type_args(
        TypeArity::Fixed(1),
        vec![Type::Int],
        ctor(TypeCtorKind::Builtin, "List"),
        span(),
    )
    .expect("binds");
    assert_eq!(sigma.args(), &[Type::Int]);
    assert_eq!(sigma.get("T"), None);
}

#[test]
fn sigma_as_map_has_one_entry_per_declared_param() {
    let params = holder_params();
    let sigma = bind_type_args(
        TypeArity::Declared(&params),
        vec![sref("Bolt")],
        ctor(TypeCtorKind::Structure, "Holder"),
        span(),
    )
    .expect("binds");
    let map = sigma.as_map();
    assert_eq!(map.len(), 2);
    assert_eq!(map.get("U"), Some(&sref("Bolt")));
    assert_eq!(map.get("T"), Some(&sref("Steel")));
}

fn sigma_of(args: Vec<Type>) -> Sigma<'static> {
    bind_type_args(
        TypeArity::Fixed(args.len()),
        args,
        ctor(TypeCtorKind::Builtin, "Probe"),
        span(),
    )
    .expect("a fixed arity equal to the count binds")
}

#[test]
fn sigma_is_concrete_for_concrete_args() {
    assert!(sigma_of(vec![Type::Int, sref("Bolt")]).is_concrete());
}

#[test]
fn sigma_is_not_concrete_with_a_type_param_at_any_depth() {
    assert!(!sigma_of(vec![Type::TypeParam("T".to_string())]).is_concrete());
    assert!(!sigma_of(vec![Type::List(Box::new(Type::TypeParam("T".to_string())))]).is_concrete());
}

#[test]
fn sigma_is_not_concrete_with_a_scalar_param_at_any_depth() {
    let applied = Type::Applied {
        name: "X".to_string(),
        args: vec![Type::ScalarParam("D".to_string())],
    };
    assert!(!sigma_of(vec![Type::Int, applied]).is_concrete());
}

#[test]
fn sigma_is_not_concrete_with_an_unbound_placeholder() {
    assert!(!sigma_of(vec![Type::unbound_placeholder("E")]).is_concrete());
}
