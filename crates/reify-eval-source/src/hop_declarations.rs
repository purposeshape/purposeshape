//! What a definition's table declares under a name a path passes through,
//! and which of it a path may go on in (docs/prds/solve-on-the-core.md D18,
//! leaves ψ₃ #12085 and ψ₄ #12087). This is the one home of that rule:
//! every declaration of a hop is a single sub, not `priv`, of a definition.
//! [`crate::path_arguments`] reports a path that breaks it, from
//! [`declared`]; [`crate::handed_paths`], which lists the paths a definition
//! is handed, and [`crate::affect_sources`], which records a claim's hops,
//! follow a path by [`next_definitions`]. So a form accepted as a hop later
//! (whether a collection is one is for #12090 to decide) is accepted here,
//! for all three. `path_arguments::parameter_type` runs before any table
//! exists: it walks the existing compile's templates and judges no path.

use reify_core::{DefinitionName, PathName};

use crate::definition_list::Definition;
use crate::group::BranchCondition;
use crate::member_kind::MemberKind;
use crate::member_table::{CollectionMember, DeclaredType, Member, MemberTable, Visibility};
use crate::path_arguments::{Declaration, Declared};
use crate::table_affects::HopGuard;

/// One declaration of a hop's name that a path goes on through.
pub(crate) struct NextDefinition<'d> {
    /// The definition the sub declared there is of.
    pub(crate) definition: &'d Definition,
    /// The guard tests that declaration is under, by [`HopGuard`]'s rule,
    /// each one's sources still empty.
    pub(crate) guards: Vec<HopGuard>,
}

/// Where a path that passes through `hop` goes on from `definition`: the
/// definition each declaration of the name leads to, in table order into
/// branches, never none. `None` where the path does not resolve there: no
/// member has the name, or a declaration of it is not a hop, or leads to a
/// definition with no table. `target` answers a definition by its name.
pub(crate) fn next_definitions<'d>(
    definition: &'d Definition,
    hop: &PathName,
    target: impl Fn(&DefinitionName) -> Option<&'d Definition>,
) -> Option<Vec<NextDefinition<'d>>> {
    let next: Vec<NextDefinition<'d>> = members_named(&definition.members, hop.as_str())
        .into_iter()
        .map(|(member, guards)| match declaration(member) {
            Declaration::Sub(name) => {
                target(name).map(|definition| NextDefinition { definition, guards })
            }
            Declaration::Unresolved
            | Declaration::PrivateSub
            | Declaration::Collection(_)
            | Declaration::Let
            | Declaration::NotASub(_) => None,
        })
        .collect::<Option<_>>()?;
    (!next.is_empty()).then_some(next)
}

/// What `table` declares under `name`, as a path's hop or last name.
pub(crate) fn declared<'t>(table: &'t MemberTable, name: &str) -> Declared<'t> {
    Declared {
        parameter: table.declares_parameter(name),
        members: members_named(table, name)
            .into_iter()
            .map(|(member, _)| declaration(member))
            .collect(),
    }
}

/// What `member` is, as a hop of a path.
fn declaration(member: &Member) -> Declaration<'_> {
    match member.kind {
        MemberKind::Sub if member.visibility == Visibility::Private => Declaration::PrivateSub,
        MemberKind::Sub => match &member.declared_type {
            DeclaredType::Definition(definition) => Declaration::Sub(definition),
            _ => Declaration::Unresolved,
        },
        MemberKind::Collection => Declaration::Collection(match member.collection {
            Some(CollectionMember::Keyed(_)) => "a keyed collection",
            _ => "a list collection",
        }),
        MemberKind::Cell | MemberKind::GeometryMember if member.parameter => {
            Declaration::NotASub("a parameter")
        }
        MemberKind::Cell | MemberKind::GeometryMember => Declaration::Let,
        MemberKind::Port => Declaration::NotASub("a port"),
        MemberKind::AssociatedFunction => Declaration::NotASub("a `fn`"),
        MemberKind::AssociatedType => Declaration::NotASub("an associated `type`"),
        MemberKind::Sketch => Declaration::NotASub("a sketch"),
        MemberKind::Constraint
        | MemberKind::CountConstraint
        | MemberKind::AppliedConstraintDefinition
        | MemberKind::AppliedPurpose
        | MemberKind::Objective
        | MemberKind::GuardedGroup
        | MemberKind::MatchGroup
        | MemberKind::Connect
        | MemberKind::Chain
        | MemberKind::Relate
        | MemberKind::Meta
        | MemberKind::ForallConstraint
        | MemberKind::ForallConnect => Declaration::NotASub("a member that is not a sub"),
    }
}

/// Each member of `table` named `name`, in table order into branches, a
/// sub's braces and a port's body not looked in, with the guard tests it is
/// under: the enclosing groups' guards read as each branch's condition,
/// outermost first, then its own guard holding.
fn members_named<'t>(table: &'t MemberTable, name: &str) -> Vec<(&'t Member, Vec<HopGuard>)> {
    fn visit<'t>(
        table: &'t MemberTable,
        name: &str,
        under: &mut Vec<HopGuard>,
        found: &mut Vec<(&'t Member, Vec<HopGuard>)>,
    ) {
        for member in table {
            if member.name.as_ref().is_some_and(|n| n.as_str() == name) {
                let own = member.guard.map(|guard| HopGuard {
                    index: guard.index,
                    condition: BranchCondition::GuardTrue,
                    sources: Vec::new(),
                });
                found.push((member, under.iter().cloned().chain(own).collect()));
            }
            for (at, branch) in member.branches.iter().enumerate() {
                let guard = member.guard.expect(
                    "every group has a guard: a where block's condition or a match's discriminant",
                );
                under.push(HopGuard {
                    index: guard.index,
                    condition: member.branch_condition(at),
                    sources: Vec::new(),
                });
                visit(branch, name, under, found);
                under.pop();
            }
        }
    }
    let mut found = Vec::new();
    visit(table, name, &mut Vec::new(), &mut found);
    found
}
