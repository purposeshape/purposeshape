//! Which members of a port's body, `port p : in T { .. }` (PRD 5.2), have
//! units. The body is lowered as a table of its own, a `PortBody`. A cell
//! of the body compiles in its declarer's own scope, as the existing
//! compile compiles it, and is typed as that compile typed the cell
//! `p.name`. Only an unguarded `param` or `let` is built: a guard written
//! in the body takes no `k` of its declarer's sequence, and that guard,
//! what it holds and every other form are lowered with no units, as members
//! at or below an alternative are.

use reify_ast::MemberDecl;

use crate::guard;

/// Whether the member `decl`, written in a port's body and, where
/// `under_guard`, in a group of it, has units: an unguarded `param` or
/// `let`.
pub(crate) fn has_units(decl: &MemberDecl, under_guard: bool) -> bool {
    matches!(decl, MemberDecl::Param(_) | MemberDecl::Let(_))
        && !under_guard
        && guard::condition(decl).is_none()
}
