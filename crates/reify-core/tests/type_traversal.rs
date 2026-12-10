//! Pins `Type`'s traversal classification (which variants carry inner types,
//! in what order) and the reify-core predicates built on it.
//!
//! The expected variant set is `TypeDiscriminants::iter()`, so a new `Type`
//! variant fails `corpus_has_an_exemplar_for_every_variant` until the corpus
//! gains an exemplar for it, and that exemplar pins its children.

use std::cell::RefCell;
use std::collections::HashSet;

use reify_core::Type;
use reify_core::overload::{type_carries_dim_param, type_carries_type_param};
use reify_core::ty::{SelectorKind, TypeDiscriminants};
use strum::IntoEnumIterator;

fn t(name: &str) -> Type {
    Type::TypeParam(name.to_string())
}

fn q(name: &str) -> Type {
    Type::ScalarParam(name.to_string())
}

fn scalar() -> Type {
    Type::dimensionless_scalar()
}

fn list(inner: Type) -> Type {
    Type::List(Box::new(inner))
}

fn set(inner: Type) -> Type {
    Type::Set(Box::new(inner))
}

fn keyed(inner: Type) -> Type {
    Type::Keyed(Box::new(inner))
}

fn option(inner: Type) -> Type {
    Type::Option(Box::new(inner))
}

fn complex(inner: Type) -> Type {
    Type::Complex(Box::new(inner))
}

fn range(inner: Type) -> Type {
    Type::Range(Box::new(inner))
}

fn point(quantity: Type) -> Type {
    Type::Point {
        n: 3,
        quantity: Box::new(quantity),
    }
}

fn vector3(quantity: Type) -> Type {
    Type::Vector {
        n: 3,
        quantity: Box::new(quantity),
    }
}

fn tensor(quantity: Type) -> Type {
    Type::Tensor {
        rank: 2,
        n: 3,
        quantity: Box::new(quantity),
    }
}

fn matrix(quantity: Type) -> Type {
    Type::Matrix {
        m: 3,
        n: 3,
        quantity: Box::new(quantity),
    }
}

fn map(key: Type, value: Type) -> Type {
    Type::Map(Box::new(key), Box::new(value))
}

fn field(domain: Type, codomain: Type) -> Type {
    Type::Field {
        domain: Box::new(domain),
        codomain: Box::new(codomain),
    }
}

fn function(params: Vec<Type>, return_type: Type) -> Type {
    Type::Function {
        params,
        return_type: Box::new(return_type),
    }
}

fn union(arms: Vec<Type>) -> Type {
    Type::Union(arms)
}

fn applied(name: &str, args: Vec<Type>) -> Type {
    Type::Applied {
        name: name.to_string(),
        args,
    }
}

fn projection(base: Type, member: &str) -> Type {
    Type::Projection {
        base: Box::new(base),
        member: member.to_string(),
    }
}

fn structure(name: &str) -> Type {
    Type::StructureRef(name.to_string())
}

fn trait_object(name: &str) -> Type {
    Type::TraitObject(name.to_string())
}

fn enumeration(name: &str) -> Type {
    Type::Enum(name.to_string())
}

#[test]
fn predicates_keep_their_pre_lambda_answers_on_nested_types() {
    // (label, type, expected type_carries_type_param, expected type_carries_dim_param)
    let rows: Vec<(&str, Type, bool, bool)> = vec![
        (
            "List<Field<T, Scalar>>",
            list(field(t("T"), scalar())),
            true,
            false,
        ),
        (
            "Option<Map<Int, Vector3<Q>>>",
            option(map(Type::Int, vector3(q("Q")))),
            false,
            true,
        ),
        (
            "Function([Int, Set<Complex<T>>]) -> Range<Int>",
            function(vec![Type::Int, set(complex(t("T")))], range(Type::Int)),
            true,
            false,
        ),
        (
            "Function([Int]) -> Union[Int, C<[Projection(T)::Out]>]",
            function(
                vec![Type::Int],
                union(vec![
                    Type::Int,
                    applied("C", vec![projection(t("T"), "Out")]),
                ]),
            ),
            true,
            false,
        ),
        ("Keyed<Tensor<Q>>", keyed(tensor(q("Q"))), false, true),
        ("Matrix<Point<T>>", matrix(point(t("T"))), true, false),
        (
            "Field<Scalar, Union[Int, Option<Q>]>",
            field(scalar(), union(vec![Type::Int, option(q("Q"))])),
            false,
            true,
        ),
        (
            "C<[StructureRef X, Projection(D<[T]>)::M]>",
            applied(
                "C",
                vec![structure("X"), projection(applied("D", vec![t("T")]), "M")],
            ),
            true,
            false,
        ),
        (
            "Map<List<T>, Int> (key, first position)",
            map(list(t("T")), Type::Int),
            true,
            false,
        ),
        (
            "Function([Option<Q>, Int]) -> Int (first param)",
            function(vec![option(q("Q")), Type::Int], Type::Int),
            false,
            true,
        ),
        (
            "Union[Set<T>, Int] (first arm)",
            union(vec![set(t("T")), Type::Int]),
            true,
            false,
        ),
        (
            "C<[Range<Q>, Int]> (first arg)",
            applied("C", vec![range(q("Q")), Type::Int]),
            false,
            true,
        ),
        (
            "Mixed: Map<T, Range<Q>>",
            map(t("T"), range(q("Q"))),
            true,
            true,
        ),
        (
            "Mixed: Function([List<Q>]) -> Keyed<T>",
            function(vec![list(q("Q"))], keyed(t("T"))),
            true,
            true,
        ),
        (
            "Mixed: Union[Point<T>, Matrix<Q>]",
            union(vec![point(t("T")), matrix(q("Q"))]),
            true,
            true,
        ),
        (
            "Mixed: Map<Option<Q>, Option<T>>",
            map(option(q("Q")), option(t("T"))),
            true,
            true,
        ),
        (
            "Mixed: Field<Set<Q>, Range<T>>",
            field(set(q("Q")), range(t("T"))),
            true,
            true,
        ),
        (
            "Mixed: Function([Vector3<T>, Complex<Q>]) -> Int",
            function(vec![vector3(t("T")), complex(q("Q"))], Type::Int),
            true,
            true,
        ),
        (
            "Mixed: Function([Tensor<T>]) -> Point<Q>",
            function(vec![tensor(t("T"))], point(q("Q"))),
            true,
            true,
        ),
        (
            "Mixed: Union[Projection(Q)::M, List<T>]",
            union(vec![projection(q("Q"), "M"), list(t("T"))]),
            true,
            true,
        ),
        (
            "Mixed: C<[Tensor<T>, Set<Q>]>",
            applied("C", vec![tensor(t("T")), set(q("Q"))]),
            true,
            true,
        ),
        (
            "Concrete: List<Set<Keyed<Option<Complex<Range<Scalar>>>>>>",
            list(set(keyed(option(complex(range(scalar())))))),
            false,
            false,
        ),
        (
            "Concrete: Map<Enum E, Field<StructureRef S, Vector3<Scalar>>>",
            map(enumeration("E"), field(structure("S"), vector3(scalar()))),
            false,
            false,
        ),
        (
            "Concrete: Function([Point<Scalar>, Tensor<Scalar>]) -> Matrix<Scalar>",
            function(vec![point(scalar()), tensor(scalar())], matrix(scalar())),
            false,
            false,
        ),
        (
            "Concrete: Union[Selector Face, Orientation(3)]",
            union(vec![
                Type::Selector(SelectorKind::Face),
                Type::Orientation(3),
            ]),
            false,
            false,
        ),
        (
            "Concrete: C<[Projection(StructureRef X)::M, TraitObject Tr]>",
            applied(
                "C",
                vec![projection(structure("X"), "M"), trait_object("Tr")],
            ),
            false,
            false,
        ),
        (
            "Concrete: leaves named like params, Union[Enum T, StructureRef Q]",
            union(vec![enumeration("T"), structure("Q")]),
            false,
            false,
        ),
        (
            "TraitObject only: Map<TraitObject Tr, Option<List<TraitObject Tr>>>",
            map(trait_object("Tr"), option(list(trait_object("Tr")))),
            false,
            false,
        ),
    ];
    for (label, ty, carries_type_param, carries_dim_param) in &rows {
        assert_eq!(
            type_carries_type_param(ty),
            *carries_type_param,
            "{label}: type_carries_type_param"
        );
        assert_eq!(
            type_carries_dim_param(ty),
            *carries_dim_param,
            "{label}: type_carries_dim_param"
        );
    }
}

/// A labelled leaf standing in for a direct child.
fn c(i: usize) -> Type {
    enumeration(&format!("c{i}"))
}

/// One exemplar per `Type` variant, with its direct children written by hand.
fn exemplars() -> Vec<(Type, Vec<Type>)> {
    vec![
        (list(c(0)), vec![c(0)]),
        (set(c(0)), vec![c(0)]),
        (keyed(c(0)), vec![c(0)]),
        (option(c(0)), vec![c(0)]),
        (complex(c(0)), vec![c(0)]),
        (range(c(0)), vec![c(0)]),
        (point(c(0)), vec![c(0)]),
        (vector3(c(0)), vec![c(0)]),
        (tensor(c(0)), vec![c(0)]),
        (matrix(c(0)), vec![c(0)]),
        (map(c(0), c(1)), vec![c(0), c(1)]),
        (field(c(0), c(1)), vec![c(0), c(1)]),
        (function(vec![c(0), c(1)], c(2)), vec![c(0), c(1), c(2)]),
        (union(vec![c(0), c(1), c(2)]), vec![c(0), c(1), c(2)]),
        (applied("C", vec![c(0), c(1)]), vec![c(0), c(1)]),
        (projection(c(0), "M"), vec![c(0)]),
        (Type::Bool, vec![]),
        (Type::Int, vec![]),
        (Type::String, vec![]),
        (scalar(), vec![]),
        (enumeration("E"), vec![]),
        (t("T"), vec![]),
        (structure("S"), vec![]),
        (trait_object("Tr"), vec![]),
        (Type::Geometry, vec![]),
        (Type::Feature, vec![]),
        (Type::Orientation(3), vec![]),
        (Type::Frame(3), vec![]),
        (Type::Transform(3), vec![]),
        (Type::AffineMap(3), vec![]),
        (Type::Plane, vec![]),
        (Type::Axis, vec![]),
        (Type::Direction, vec![]),
        (Type::BoundingBox, vec![]),
        (q("Q"), vec![]),
        (Type::Error, vec![]),
        (Type::Selector(SelectorKind::Face), vec![]),
        (Type::AnySelector, vec![]),
        (Type::Relation, vec![]),
    ]
}

#[test]
fn corpus_has_an_exemplar_for_every_variant() {
    let covered: HashSet<TypeDiscriminants> = exemplars()
        .iter()
        .map(|(ty, _)| TypeDiscriminants::from(ty))
        .collect();
    let missing: Vec<TypeDiscriminants> = TypeDiscriminants::iter()
        .filter(|variant| !covered.contains(variant))
        .collect();
    assert!(
        missing.is_empty(),
        "type_traversal corpus has no exemplar for Type variant(s) {missing:?}; \
         add one whose direct children are labelled leaves"
    );
}

#[test]
fn children_yield_each_variants_direct_inner_types_in_order() {
    for (ty, expected) in exemplars() {
        let children: Vec<Type> = ty.children().cloned().collect();
        assert_eq!(
            children,
            expected,
            "{:?}: children",
            TypeDiscriminants::from(&ty)
        );
    }
}

/// `Function([List<c0>, c1]) -> Map<c2, C<[c3]>>`
fn nested() -> Type {
    function(vec![list(c(0)), c(1)], map(c(2), applied("C", vec![c(3)])))
}

/// Every type in `nested()`, self first, then each child subtree in order.
fn nested_pre_order() -> Vec<Type> {
    vec![
        nested(),
        list(c(0)),
        c(0),
        c(1),
        map(c(2), applied("C", vec![c(3)])),
        c(2),
        applied("C", vec![c(3)]),
        c(3),
    ]
}

/// Runs `any_descendant` over `nested()` with a predicate that records each type
/// it sees and matches `target`; returns the answer and the recorded sequence.
fn record_any_descendant(target: Option<&Type>) -> (bool, Vec<Type>) {
    let seen = RefCell::new(Vec::new());
    let found = nested().any_descendant(&|ty: &Type| {
        seen.borrow_mut().push(ty.clone());
        Some(ty) == target
    });
    (found, seen.into_inner())
}

#[test]
fn any_descendant_visits_self_then_each_child_subtree_in_order() {
    let (found, seen) = record_any_descendant(None);
    assert!(!found);
    assert_eq!(seen, nested_pre_order());
}

#[test]
fn any_descendant_tests_self_and_stops_at_the_first_match() {
    let (found, seen) = record_any_descendant(Some(&nested()));
    assert!(found, "a predicate matching the root");
    assert_eq!(seen, vec![nested()], "a predicate matching the root");

    let (found, seen) = record_any_descendant(Some(&c(1)));
    assert!(found, "a predicate matching c1");
    assert_eq!(seen, nested_pre_order()[..4], "a predicate matching c1");

    let (found, _) = record_any_descendant(Some(&c(3)));
    assert!(found, "a predicate matching the deepest leaf c3");

    let (found, _) = record_any_descendant(Some(&c(9)));
    assert!(!found, "a predicate matching nothing");
}
