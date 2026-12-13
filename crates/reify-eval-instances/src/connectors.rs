//! The connector subs an instance's typed connects declare (PRD 5.2, design
//! Part 10): one per `connect … : Name { .. }` of a table, at `/connect[k]`,
//! or `/braces/connect[k]` for one written in a sub's braces, `k` being the
//! connect's `Connection.index`, which the lowering numbers once. A connect
//! with no type declares nothing there.
//!
//! A connector is the instance kind over its definition's table, a sub of
//! the instance whose table holds the connect, declared under the guards
//! the connect is written under. Its declarer writes its arguments in call
//! form, and an `auto` among them is an unknown of the declarer at
//! `/auto[connect[k].parameter]` ([`crate::argument_unknowns`]). It answers
//! no-kind-supplied instead at or below an alternative (θ₂, #10648), and
//! where the `sub` row of the table of member kinds is empty.

use reify_eval_core::{Declaration, Step};
use reify_eval_source::{Connection, Connector, MemberKind, MemberTable};

use crate::declarations::{self, Instantiation};
use crate::failure::InstanceFailure;
use crate::kind_ids;
use crate::member_kinds::MemberKinds;
use crate::placement::{Placement, each_member};
use crate::table_site::TableSite;
use crate::written_arguments::{WrittenArguments, WrittenFor};

/// A connector, the `k` of its connect, how it is evaluated, and the guard
/// cells it is declared under, outermost first.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct DeclaredConnector {
    k: u64,
    evaluated_by: ConnectorEvaluation,
    guards: Vec<Step>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum ConnectorEvaluation {
    /// By the instance kind, instantiating as this says.
    Instance(Box<Instantiation>),
    /// By no kind: the connector answers this failure.
    Failure(InstanceFailure),
}

/// The connector of each typed connect `table`, written at `site`, holds,
/// in the order of their connects' `k`.
pub(crate) fn declared(
    table: &MemberTable,
    member_kinds: &MemberKinds,
    site: TableSite<'_>,
) -> Vec<DeclaredConnector> {
    let mut connectors = Vec::new();
    each_member(
        table,
        site,
        &Placement::default(),
        &mut |member, placement| {
            let Some(connection) = &member.connection else {
                return;
            };
            let Some(connector) = &connection.connector else {
                return;
            };
            connectors.push(DeclaredConnector {
                k: connection.index,
                evaluated_by: evaluation(connection, connector, placement, member_kinds, site),
                guards: placement.under(site, member.guard),
            });
        },
    );
    connectors.sort_by_key(|connector| connector.k);
    connectors
}

/// How the connector `connector` of `connection`, written at `site` and
/// `placement`, is evaluated.
fn evaluation(
    connection: &Connection,
    connector: &Connector,
    placement: &Placement,
    member_kinds: &MemberKinds,
    site: TableSite<'_>,
) -> ConnectorEvaluation {
    let no_kind_supplied = |under_guard| {
        ConnectorEvaluation::Failure(InstanceFailure::NoKindSupplied {
            member: MemberKind::Sub,
            under_guard,
        })
    };
    if placement.in_alternative {
        return no_kind_supplied(true);
    }
    if member_kinds.recipe(MemberKind::Sub) != Some(kind_ids::INSTANCE) {
        return no_kind_supplied(false);
    }
    ConnectorEvaluation::Instance(Box::new(Instantiation {
        definition: connector.definition.clone(),
        arguments: WrittenArguments::new(
            site.owner().clone(),
            WrittenFor::connector(connection.index),
            connector.arguments.clone(),
        ),
        braces: None,
    }))
}

/// The step of each of `connectors`, in order, `step` giving the step of
/// the connector of connect `k` where they are declared.
pub(crate) fn steps(
    connectors: &[DeclaredConnector],
    step: fn(u64) -> Step,
) -> impl Iterator<Item = Step> + '_ {
    connectors.iter().map(move |connector| step(connector.k))
}

/// The connector of connect `k` among `connectors`, declared by an instance
/// that is a root or not, under its guards.
pub(crate) fn declaration(
    connectors: &[DeclaredConnector],
    k: u64,
    at_root: bool,
) -> Option<Declaration> {
    let connector = connectors.iter().find(|connector| connector.k == k)?;
    let declaration = match &connector.evaluated_by {
        ConnectorEvaluation::Instance(instantiation) => {
            declarations::member(kind_ids::INSTANCE, Some(instantiation), at_root)
        }
        ConnectorEvaluation::Failure(failure) => declarations::unsupplied(failure),
    };
    Some(declarations::under_guards(declaration, &connector.guards))
}
