//! The unknowns a member table's syntax tree shows that an instance's
//! `problem` cannot list yet (#10659): an `auto` written as a connector's
//! parameter, or as a sub's placement. Lowering keeps them beside the table,
//! and the pass of [`crate::can_read`] records them in the table's reads,
//! before those its units write.

use reify_ast::{ConnectDecl, ForallConnectBody, MemberDecl};

use crate::group::held_branches;
use crate::module_context::identifier;
use crate::table_reads::UnlistedUnknown;
use crate::written_auto::is_auto;

/// The unknowns the members `written`, their groups' branches included,
/// write where an instance's `problem` cannot list them yet.
pub(crate) fn in_syntax<'d>(
    written: impl IntoIterator<Item = &'d MemberDecl>,
) -> Vec<UnlistedUnknown> {
    let mut found = Vec::new();
    for decl in written {
        match decl {
            MemberDecl::Connect(connect) => found.extend(connector_autos(connect)),
            MemberDecl::ForallConnect(forall) => {
                if let ForallConnectBody::Connect(connect) = &forall.body {
                    found.extend(connector_autos(connect));
                }
            }
            MemberDecl::Sub(sub) if sub.pose_expr.as_ref().is_some_and(is_auto) => {
                found.push(UnlistedUnknown::Placement {
                    sub: identifier(&sub.name),
                });
            }
            _ => {}
        }
        for branch in held_branches(decl) {
            found.extend(in_syntax(branch));
        }
    }
    found
}

fn connector_autos(connect: &ConnectDecl) -> impl Iterator<Item = UnlistedUnknown> + '_ {
    connect
        .params
        .iter()
        .filter(|(_, value)| is_auto(value))
        .map(|(parameter, _)| UnlistedUnknown::ConnectorParameter {
            parameter: identifier(parameter),
        })
}
