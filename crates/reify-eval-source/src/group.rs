//! A group's branches: the members a `where` block or a declaration-level
//! match holds, and what each branch is written under (PRD 5.2). A `where`
//! block's then-branch is under its guard true and its else branch under it
//! false; a match arm is under the match's discriminant being one of the
//! arm's variants. The branches and their conditions come from one pass over
//! the form, so the two cannot disagree.

use reify_ast::MemberDecl;
use reify_core::PathName;

use crate::module_context::identifier;

/// What the members of one branch of a group are written under, read
/// against the group's guard: a `where` block's condition, or a match's
/// discriminant.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum BranchCondition {
    /// The guard holds: a `where` block's then-branch.
    GuardTrue,
    /// The guard does not hold: a `where` block's else branch.
    GuardFalse,
    /// The discriminant is one of these variants: a match arm, `A | B`
    /// listing both. A declaration-level match has no wildcard arm.
    GuardIsOneOf(Vec<PathName>),
}

/// The branches the group `decl` holds, in table order, each with what it is
/// written under: a `where` block's then-members and else-members, or one
/// per arm of a match; none for a form that is no group.
pub(crate) fn conditioned_branches(decl: &MemberDecl) -> Vec<(BranchCondition, &[MemberDecl])> {
    match decl {
        MemberDecl::GuardedGroup(group) => vec![
            (BranchCondition::GuardTrue, group.members.as_slice()),
            (BranchCondition::GuardFalse, group.else_members.as_slice()),
        ],
        MemberDecl::MatchArmDeclGroup(group) => group
            .arms
            .iter()
            .map(|arm| {
                let variants = arm.patterns.iter().map(|p| identifier(p)).collect();
                (
                    BranchCondition::GuardIsOneOf(variants),
                    std::slice::from_ref(arm.member.as_ref()),
                )
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// The members of each branch the group `decl` holds, as
/// [`conditioned_branches`] gives them.
pub(crate) fn held_branches(decl: &MemberDecl) -> Vec<&[MemberDecl]> {
    conditioned_branches(decl)
        .into_iter()
        .map(|(_, members)| members)
        .collect()
}
