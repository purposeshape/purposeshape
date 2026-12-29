//! `walk_type_for_applied` visits every `Type::Applied` node pre-order,
//! through every child slot a type has.

use reify_core::Type;

use super::{walk_type_for_applied, walk_type_for_applied_where};

fn applied(name: &str) -> Type {
    Type::applied(name, vec![])
}

fn boxed(name: &str) -> Box<Type> {
    Box::new(applied(name))
}

#[test]
fn walk_type_for_applied_visits_every_applied_node_pre_order_through_each_child_slot() {
    let ty = Type::applied(
        "root",
        vec![
            Type::List(boxed("list")),
            Type::Set(boxed("set")),
            Type::Option(boxed("option")),
            Type::Keyed(boxed("keyed")),
            Type::Range(boxed("range")),
            Type::Complex(boxed("complex")),
            Type::Map(boxed("map key"), boxed("map value")),
            Type::Field {
                domain: boxed("domain"),
                codomain: boxed("codomain"),
            },
            Type::Function {
                params: vec![applied("param 0"), applied("param 1")],
                return_type: boxed("return"),
            },
            Type::Union(vec![applied("arm 0"), applied("arm 1")]),
            Type::projection(applied("base"), "Out"),
            Type::point3(applied("point")),
            Type::vec3(applied("vector")),
            Type::tensor(2, 3, applied("tensor")),
            Type::matrix(3, 3, applied("matrix")),
            Type::applied("outer", vec![applied("inner"), applied("inner sibling")]),
        ],
    );

    let mut seen = Vec::new();
    walk_type_for_applied(&ty, &mut |name, args| seen.push((name, args.len())));

    assert_eq!(
        seen,
        [
            ("root", 16),
            ("list", 0),
            ("set", 0),
            ("option", 0),
            ("keyed", 0),
            ("range", 0),
            ("complex", 0),
            ("map key", 0),
            ("map value", 0),
            ("domain", 0),
            ("codomain", 0),
            ("param 0", 0),
            ("param 1", 0),
            ("return", 0),
            ("arm 0", 0),
            ("arm 1", 0),
            ("base", 0),
            ("point", 0),
            ("vector", 0),
            ("tensor", 0),
            ("matrix", 0),
            ("outer", 2),
            ("inner", 0),
            ("inner sibling", 0),
        ]
    );

    for leaf in [Type::Bool, Type::StructureRef("S".to_string())] {
        walk_type_for_applied(&leaf, &mut |name, _| {
            panic!("{leaf} holds no applied type, but the walk visited `{name}`")
        });
    }
}

#[test]
fn a_skipped_argument_is_not_descended_into_and_its_siblings_are() {
    let ty = Type::List(Box::new(Type::applied(
        "head",
        vec![
            applied("first"),
            Type::applied("skipped", vec![applied("under skipped")]),
            applied("third"),
        ],
    )));

    let mut seen = Vec::new();
    walk_type_for_applied_where(
        &ty,
        &|head, position, _| (head, position) == ("head", 1),
        &mut |name, _| seen.push(name),
    );

    assert_eq!(seen, ["head", "first", "third"]);
}
