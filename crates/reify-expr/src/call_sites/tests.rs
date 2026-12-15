//! The chain a lambda application gives the constructors in its body: the
//! numbering a built-in's iterating site takes for its lambda arguments, the
//! fallback for any other body, an application no site numbers, and a set
//! among a built-in's arguments, which numbers its applications as a list
//! does.

use std::collections::BTreeSet;

use reify_core::{CallChain, Type};
use reify_ir::{CompiledExpr, CompiledExprKind, StructureTypeId, Value, ValueMap};

use super::{Chain, MadeAt};

/// The chain of these numbers.
fn chain(numbers: &[u64]) -> CallChain {
    CallChain::new(numbers.to_vec()).expect("a non-empty chain")
}

fn plate_type() -> Type {
    Type::StructureRef("Plate".to_string())
}

fn plates_type() -> Type {
    Type::List(Box::new(plate_type()))
}

fn plate() -> CompiledExpr {
    CompiledExpr::structure_instance_ctor(
        StructureTypeId::REGISTRY_FREE,
        "Plate".to_string(),
        0,
        vec![],
        vec![],
        vec![],
        vec![],
        None,
        plate_type(),
    )
}

fn list(items: Vec<CompiledExpr>) -> CompiledExpr {
    CompiledExpr::list_literal(items, plates_type())
}

/// Item `index` of the list literal `list`.
fn item(list: &CompiledExpr, index: usize) -> &CompiledExpr {
    let CompiledExprKind::ListLiteral(items) = &list.kind else {
        panic!("a list literal");
    };
    &items[index]
}

/// `[plate, plate]`: its second constructor is site 1 of its tree.
fn two_plates() -> CompiledExpr {
    list(vec![plate(), plate()])
}

/// A built-in call given a lambda over `body`, which makes it a site.
fn built_in_site(body: CompiledExpr) -> CompiledExpr {
    let function = Type::Function {
        params: vec![Type::Int],
        return_type: Box::new(plates_type()),
    };
    CompiledExpr::method_call(
        CompiledExpr::literal(Value::Int(2), Type::Int),
        "generate".to_string(),
        vec![CompiledExpr::lambda(vec![], vec![], body, vec![], function)],
        plates_type(),
    )
}

/// `[plate, generate(2, |k| [plate, plate])]`: the built-in, item 1, is site
/// 1 of the root.
fn root() -> CompiledExpr {
    list(vec![plate(), built_in_site(two_plates())])
}

/// What a built-in site iterates: a count, or `collection`, beside the
/// lambda value the walk applies, whose body is `[plate, plate]`.
fn iterated_with(collection: Value) -> [Value; 2] {
    let lambda = Value::Lambda {
        params: vec![],
        body: Box::new(two_plates()),
        captures: ValueMap::new(),
    };
    [collection, lambda]
}

/// The body of the lambda among `iterated`, the very one the site is given.
fn lambda_body(iterated: &[Value; 2]) -> &CompiledExpr {
    let Value::Lambda { body, .. } = &iterated[1] else {
        panic!("a lambda value");
    };
    body
}

/// The second constructor of `applied`, at applications 0 and 1 of the
/// root's built-in site given `iterated`.
fn made_at_two_applications(iterated: &[Value; 2], applied: &CompiledExpr) -> Vec<MadeAt> {
    let root = root();
    let chain = Chain::new();
    chain.enter_tree(&root);
    chain.within_iterating_site(item(&root, 1), iterated, || {
        (0..2)
            .map(|_| {
                chain.enter_application(applied);
                let at = chain.of_call(item(applied, 1));
                chain.leave_application();
                at
            })
            .collect()
    })
}

#[test]
fn a_lambda_applied_at_a_built_in_site_is_numbered_in_its_own_tree() {
    let iterated = iterated_with(Value::Int(2));
    assert_eq!(
        made_at_two_applications(&iterated, lambda_body(&iterated)),
        vec![
            MadeAt::Chain(chain(&[1, 0, 1])),
            MadeAt::Chain(chain(&[1, 1, 1]))
        ]
    );
}

#[test]
fn a_body_the_site_was_not_given_is_numbered_afresh_with_the_same_chains() {
    let iterated = iterated_with(Value::Int(2));
    let fresh = lambda_body(&iterated).clone();
    assert_eq!(
        made_at_two_applications(&iterated, &fresh),
        vec![
            MadeAt::Chain(chain(&[1, 0, 1])),
            MadeAt::Chain(chain(&[1, 1, 1]))
        ]
    );
}

#[test]
fn an_application_no_site_numbers_names_nothing_below_it_even_through_a_built_in_site() {
    let outer_body = list(vec![built_in_site(two_plates())]);
    let iterated = iterated_with(Value::Int(2));
    let inner_body = lambda_body(&iterated);
    let root = root();
    let chain = Chain::new();
    chain.enter_tree(&root);
    chain.enter_application(&outer_body);
    let at = chain.within_iterating_site(item(&outer_body, 0), &iterated, || {
        chain.enter_application(inner_body);
        let at = chain.of_call(item(inner_body, 1));
        chain.leave_application();
        at
    });
    chain.leave_application();
    assert_eq!(at, MadeAt::Unnumbered);
}

/// What, on the way to the constructor, has no number.
#[derive(Debug, Clone, Copy)]
enum NoNumber {
    Nothing,
    /// The built-in site is reached through an application no site numbers.
    ALink,
    /// The constructor is in no numbered tree.
    TheConstructor,
}

/// The second constructor of the lambda's body, at the first application of
/// the root's built-in site iterating `collection`, with `missing` unnumbered.
fn made_in_built_in_over(collection: Value, missing: NoNumber) -> MadeAt {
    let root = root();
    let iterated = iterated_with(collection);
    let body = lambda_body(&iterated);
    let stray = plate();
    let chain = Chain::new();
    chain.enter_tree(&root);
    if let NoNumber::ALink = missing {
        chain.enter_application(&root);
    }
    chain.within_iterating_site(item(&root, 1), &iterated, || {
        chain.enter_application(body);
        let ctor = match missing {
            NoNumber::TheConstructor => &stray,
            NoNumber::Nothing | NoNumber::ALink => item(body, 1),
        };
        let at = chain.of_call(ctor);
        chain.leave_application();
        at
    })
}

/// A built-in site iterates its applications, numbered in turn, whatever
/// its other arguments hold: a set among them names its applications as a
/// list does, and only what has no number leaves a chain unnumbered.
#[test]
fn a_built_in_site_given_a_set_numbers_its_applications_as_for_a_list() {
    let set = || Value::Set(BTreeSet::from([Value::Int(1), Value::Int(2)]));
    let list = || Value::List(vec![Value::Int(1), Value::Int(2)]);
    for collection in [set(), list()] {
        assert_eq!(
            made_in_built_in_over(collection.clone(), NoNumber::Nothing),
            MadeAt::Chain(chain(&[1, 0, 1])),
            "{collection:?}"
        );
        for missing in [NoNumber::ALink, NoNumber::TheConstructor] {
            assert_eq!(
                made_in_built_in_over(collection.clone(), missing),
                MadeAt::Unnumbered,
                "{collection:?}, {missing:?}"
            );
        }
    }
}
