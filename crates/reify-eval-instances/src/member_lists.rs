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
