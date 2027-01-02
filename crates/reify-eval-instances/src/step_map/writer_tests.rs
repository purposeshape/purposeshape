//! Who wrote an instance ([`writer_of`]), by the last of its steps.

use reify_core::{CallChain, PathElement, PathKey};

use super::{WriterOf, element, made, open, open_chain, writer_of};
use crate::test_support::member_step;

/// An instance's writer is its declarer, and an element's is its
/// collection's declarer. The instance the steps are below has its writer
/// outside them. A made or an opened instance has none, though it is the
/// writer of what it declares. An element with no collection's step above it
/// has none, since the steps do not say who declares it.
#[test]
fn an_instance_is_written_by_its_declarer_and_a_made_or_opened_one_by_none() {
    let sub = member_step;
    let position = element(&PathElement::Index(0));
    let key = element(&PathElement::Key(PathKey::new("a")));
    let site = CallChain::new(vec![0]).expect("a chain of one site");
    for (instance, writer) in [
        (vec![], WriterOf::Outside),
        (vec![sub("m")], WriterOf::Below(&[])),
        (vec![sub("m"), sub("other")], WriterOf::Below(&[sub("m")])),
        (vec![sub("xs"), position.clone()], WriterOf::Below(&[])),
        (
            vec![sub("m"), sub("xs"), key.clone()],
            WriterOf::Below(&[sub("m")]),
        ),
        (
            vec![sub("xs"), key.clone(), sub("leaf")],
            WriterOf::Below(&[sub("xs"), key.clone()]),
        ),
        (vec![sub("d"), made(&site)], WriterOf::NoOne),
        (vec![sub("d"), open()], WriterOf::NoOne),
        (vec![sub("d"), open_chain(&site)], WriterOf::NoOne),
        (
            vec![sub("d"), made(&site), sub("leaf")],
            WriterOf::Below(&[sub("d"), made(&site)]),
        ),
        (vec![position], WriterOf::NoOne),
        (vec![key], WriterOf::NoOne),
    ] {
        assert_eq!(writer_of(&instance), writer, "{instance:?}");
    }
}
