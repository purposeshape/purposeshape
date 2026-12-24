//! The chain a lambda application gives the constructors in its body: the
//! numbering a built-in's iterating site takes for its lambda arguments, the
//! fallback for any other body, an application no site numbers, and a set
//! among a built-in's arguments, which numbers its applications as a list
//! does. And the numbering of built-in calls, a sequence of its own beside
//! sites and member reads, with the chain a call inside a quantifier asks at.

use std::collections::BTreeSet;

use reify_ast::QuantifierKind;
use reify_core::{CallChain, ChainLink, Type, ValueCellId};
use reify_ir::{CompiledExpr, CompiledExprKind, StructureTypeId, Value, ValueMap};
use reify_test_support::builders::std_call;

use super::{Chain, MadeAt, TreeNumbers};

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

// ── built-in calls ──────────────────────────────────────────────────────────

fn shape(member: &str) -> CompiledExpr {
    CompiledExpr::value_ref(ValueCellId::new("Probe", member), Type::Geometry)
}

fn volume_of(operand: CompiledExpr) -> CompiledExpr {
    std_call("volume", vec![operand], Type::length())
}

/// `[volume(a), Plate(), abs(volume(b)), [Plate(), …][0].t]`: four built-in
/// calls, in pre-order `volume(a)`, `abs(..)`, `volume(b)`, then none in
/// the member read, beside two sites and one member read.
fn calls_sites_and_a_member_read() -> CompiledExpr {
    let member_read = CompiledExpr::index_access(
        CompiledExpr::index_access(
            list(vec![plate()]),
            CompiledExpr::literal(Value::Int(0), Type::Int),
            plate_type(),
        ),
        CompiledExpr::literal(Value::String("t".to_string()), Type::String),
        Type::length(),
    );
    list(vec![
        volume_of(shape("a")),
        plate(),
        std_call("abs", vec![volume_of(shape("b"))], Type::length()),
        member_read,
    ])
}

/// Built-in calls are numbered from 0 in pre-order of the tree, in a
/// sequence of their own: a site or a member read between two calls takes
/// none of their numbers, and a call nested in a call follows it.
#[test]
fn built_in_calls_are_numbered_in_pre_order_in_a_sequence_of_their_own() {
    let tree = calls_sites_and_a_member_read();
    let numbers = TreeNumbers::of_tree(&tree);
    let abs = item(&tree, 2);
    let CompiledExprKind::FunctionCall { args, .. } = &abs.kind else {
        panic!("`abs(..)` is a built-in call");
    };
    assert_eq!(numbers.call(item(&tree, 0)), Some(0), "`volume(a)`");
    assert_eq!(numbers.call(abs), Some(1), "`abs(..)`");
    assert_eq!(numbers.call(&args[0]), Some(2), "`volume(b)`");
    assert_eq!(
        numbers.call(item(&tree, 1)),
        None,
        "a constructor is no call"
    );
    assert_eq!(
        numbers.call(item(&tree, 3)),
        None,
        "a member read is no call"
    );
    assert_eq!(
        numbers.site(item(&tree, 1)),
        Some(0),
        "the sites keep theirs"
    );
    let inner_plate = {
        let CompiledExprKind::IndexAccess { object, .. } = &item(&tree, 3).kind else {
            panic!("a member read");
        };
        let CompiledExprKind::IndexAccess { object, .. } = &object.kind else {
            panic!("an index");
        };
        item(object, 0)
    };
    assert_eq!(numbers.site(inner_plate), Some(1));
    assert_eq!(numbers.member_read(item(&tree, 3)), Some(0));
}

/// A call's chain is the walk's links, then the call's own number; inside
/// a quantifier it holds the element's link, so each element's call asks
/// at its own chain.
#[test]
fn a_call_inside_a_quantifier_asks_at_the_element_s_link() {
    let call = volume_of(shape("q"));
    let quantifier = CompiledExpr::quantifier(
        QuantifierKind::Exists,
        "q".to_string(),
        ValueCellId::new("Probe", "q"),
        CompiledExpr::list_literal(
            vec![shape("a"), shape("b")],
            Type::List(Box::new(Type::Geometry)),
        ),
        std_call("max", vec![call.clone(), call], Type::length()),
    );
    let root = list(vec![volume_of(shape("a")), quantifier]);
    let quantifier = item(&root, 1);
    let CompiledExprKind::Quantifier { predicate, .. } = &quantifier.kind else {
        panic!("a quantifier");
    };
    let CompiledExprKind::FunctionCall { args, .. } = &predicate.kind else {
        panic!("the predicate is a built-in call");
    };
    let walk = Chain::new();
    walk.enter_tree(&root);
    assert_eq!(
        walk.of_call_read(item(&root, 0)),
        MadeAt::Chain(chain(&[0]))
    );
    walk.enter_iterating_site(quantifier);
    let at: Vec<MadeAt> = [0, 1]
        .into_iter()
        .map(|index| {
            walk.enter_element(ChainLink::Number(index));
            let at = walk.of_call_read(&args[1]);
            walk.leave_link();
            at
        })
        .collect();
    walk.leave_link();
    // `volume(a)` is call 0, the predicate's `max` call 1, its operands 2
    // and 3; the quantifier is site 0.
    assert_eq!(
        at,
        vec![
            MadeAt::Chain(chain(&[0, 0, 3])),
            MadeAt::Chain(chain(&[0, 1, 3]))
        ]
    );
}
