//! A port's body, `port p : in T { .. }` (PRD 5.2): its direction and the
//! members it writes, lowered as a table of their own. A cell of the body
//! compiles in its declarer's own scope, as the existing compile compiles
//! it, and is typed as that compile typed the cell `p.name`. Only an
//! unguarded `param` or `let` is built: a guard written in the body takes
//! no `k` of its declarer's sequence, and that guard, what it holds and
//! every other form are lowered with no units, as members at or below an
//! alternative are.

use reify_ast::{MemberDecl, PortDecl};
use reify_core::PortDirection;

use crate::guard;
use crate::member_table::MemberTable;

/// What a port's body writes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PortBody {
    /// Its direction; `None` for a port written with none.
    pub direction: Option<PortDirection>,
    /// The members its body writes, each lowered as a definition's member
    /// is, with units only for an unguarded cell.
    pub cells: MemberTable,
}

/// The body of `port`, its members lowered by `lower_cells`.
pub(crate) fn lower(
    port: &PortDecl,
    lower_cells: impl FnOnce(&[MemberDecl]) -> MemberTable,
) -> PortBody {
    PortBody {
        direction: port.direction,
        cells: lower_cells(&port.members),
    }
}

/// Whether the member `decl`, written in a port's body and, where
/// `under_guard`, in a group of it, has units: an unguarded `param` or
/// `let`.
pub(crate) fn has_units(decl: &MemberDecl, under_guard: bool) -> bool {
    matches!(decl, MemberDecl::Param(_) | MemberDecl::Let(_))
        && !under_guard
        && guard::condition(decl).is_none()
}
