//! What a list of member values reads (PRD 5.4): the values of an
//! instance's present subs and collections, for `children`, `members` and
//! `descendants` ([`of_members`]), and of a collection's elements, for its
//! value ([`collection_value`]) and its descendants
//! ([`collection_descendants`]). Each is a list of steps below the node's
//! declarer, read in order, each read either one element or a list spliced
//! in.
//!
//! The rules follow docs/prds/v0_6/structural-query-traversal.md §2.1, in
//! declaration order: `children` is each sub's value and each collection's
//! value as one element; `members` splices a collection's elements in;
//! `descendants` is, pre-order, each sub's value then its descendants, and
//! each collection's descendants. A collection's element is listed as a sub
//! is.

use reify_core::PathName;
use reify_eval_core::Step;
use reify_eval_source::InstanceQuery;

use crate::step_map;

/// One read of a list of member values, at steps below its declarer.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum Listed {
    /// The value there is one element.
    Value(Vec<Step>),
    /// The list there is spliced in, element by element.
    Splice(Vec<Step>),
}

/// The reads a list of member values folds, in order.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct MemberValues(pub(crate) Vec<Listed>);

/// What a listed member is: a sub, or a collection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Contained {
    Sub,
    Collection,
}

/// What `query` lists of an instance whose subs and collections are
/// `members`, in declaration order.
pub(crate) fn of_members<'m>(
    query: InstanceQuery,
    members: impl IntoIterator<Item = (&'m PathName, Contained)>,
) -> MemberValues {
    MemberValues(
        members
            .into_iter()
            .flat_map(|(name, contained)| listed(query, step_map::member(name), contained))
            .collect(),
    )
}

/// The value of a collection whose elements are at `elements`: each
/// element's value, as one element.
pub(crate) fn collection_value(elements: impl IntoIterator<Item = Step>) -> MemberValues {
    MemberValues(
        elements
            .into_iter()
            .map(|element| Listed::Value(value_at(&element)))
            .collect(),
    )
}

/// The descendants of a collection whose elements are at `elements`: each
/// element's value, then its descendants spliced in, as `descendants` lists
/// a sub.
pub(crate) fn collection_descendants(elements: impl IntoIterator<Item = Step>) -> MemberValues {
    MemberValues(
        elements
            .into_iter()
            .flat_map(|element| listed(InstanceQuery::Descendants, element, Contained::Sub))
            .collect(),
    )
}

/// What `query` lists of the member at `at`, a `contained`.
fn listed(query: InstanceQuery, at: Step, contained: Contained) -> Vec<Listed> {
    match (query, contained) {
        (InstanceQuery::Children, _) | (InstanceQuery::Members, Contained::Sub) => {
            vec![Listed::Value(value_at(&at))]
        }
        (InstanceQuery::Members, Contained::Collection) => vec![Listed::Splice(value_at(&at))],
        (InstanceQuery::Descendants, Contained::Sub) => {
            vec![
                Listed::Value(value_at(&at)),
                Listed::Splice(descendants_at(&at)),
            ]
        }
        (InstanceQuery::Descendants, Contained::Collection) => {
            vec![Listed::Splice(descendants_at(&at))]
        }
    }
}

/// The steps to the value of the node at `at`.
fn value_at(at: &Step) -> Vec<Step> {
    vec![at.clone(), step_map::as_value()]
}

/// The steps to the descendants of the node at `at`.
fn descendants_at(at: &Step) -> Vec<Step> {
    vec![
        at.clone(),
        step_map::structural_query(InstanceQuery::Descendants),
    ]
}

#[cfg(test)]
mod tests {
    use reify_core::{PathElement, PathName};
    use reify_eval_core::Step;
    use reify_eval_source::InstanceQuery::{self, Children, Descendants, Members};

    use super::Contained::{Collection, Sub};
    use super::{Listed, MemberValues, collection_descendants, collection_value, of_members};
    use crate::step_map;

    fn name(text: &str) -> PathName {
        PathName::new(text).expect("a test name is an identifier")
    }

    fn position(index: u64) -> Step {
        step_map::element(&PathElement::Index(index))
    }

    /// The value at `at`, as one element.
    fn value(at: Step) -> Listed {
        Listed::Value(vec![at, step_map::as_value()])
    }

    /// The value at `at`, a collection's, its elements spliced in.
    fn spliced(at: Step) -> Listed {
        Listed::Splice(vec![at, step_map::as_value()])
    }

    /// The descendants of the node at `at`, spliced in.
    fn below(at: Step) -> Listed {
        Listed::Splice(vec![at, step_map::structural_query(Descendants)])
    }

    #[test]
    fn each_query_lists_a_sub_and_a_collection_by_its_own_rule() {
        let (bolt, holes) = (name("bolt"), name("holes"));
        let sub = || step_map::member(&bolt);
        let collection = || step_map::member(&holes);
        let rows: [(InstanceQuery, Vec<Listed>, Vec<Listed>); 3] = [
            (Children, vec![value(sub())], vec![value(collection())]),
            (Members, vec![value(sub())], vec![spliced(collection())]),
            (
                Descendants,
                vec![value(sub()), below(sub())],
                vec![below(collection())],
            ),
        ];
        for (query, of_sub, of_collection) in rows {
            assert_eq!(
                of_members(query, [(&bolt, Sub)]),
                MemberValues(of_sub.clone()),
                "{query:?} of a sub"
            );
            assert_eq!(
                of_members(query, [(&holes, Collection)]),
                MemberValues(of_collection.clone()),
                "{query:?} of a collection"
            );
            assert_eq!(
                of_members(query, [(&bolt, Sub), (&holes, Collection)]),
                MemberValues([of_sub, of_collection].concat()),
                "{query:?} of both, in declaration order"
            );
        }
    }

    #[test]
    fn a_collections_value_is_each_elements_value_as_one_element() {
        assert_eq!(
            collection_value([position(0), position(1)]),
            MemberValues(vec![value(position(0)), value(position(1))])
        );
        assert_eq!(collection_value([]), MemberValues(vec![]));
    }

    #[test]
    fn a_collections_descendants_list_each_element_as_a_sub() {
        assert_eq!(
            collection_descendants([position(0), position(1)]),
            MemberValues(vec![
                value(position(0)),
                below(position(0)),
                value(position(1)),
                below(position(1)),
            ])
        );
        assert_eq!(collection_descendants([]), MemberValues(vec![]));
    }
}
