//! What an instance's own table says its display list and its export set
//! are made from (docs/prds/geometry-on-the-core.md 5.8): its single subs,
//! in declaration order, each with its aux mark and whether it is written
//! with `at`, and the names of its members written `aux`. Both kinds are
//! handed it as one constant, so which subs are drawn and which names are
//! hidden is decided once, here. A collection sub is in neither set (PRD
//! 5.8), so it is none of the subs.

use reify_core::PathName;
use reify_eval_core::Hash128;

use crate::at_cells::{self, DeclaredAt};
use crate::content::content_of;
use crate::member_evaluation::DeclaredMember;
use crate::member_lists::Contained;

/// An instance's single subs and the names of its members written `aux`,
/// each in declaration order and each name once, as its declared members
/// are.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct DrawnMembers {
    subs: Vec<DrawnSub>,
    hidden: Vec<PathName>,
}

/// A single sub: its name, whether it is written `aux`, and whether it is
/// written with `at`, so has a placement cell.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct DrawnSub {
    name: PathName,
    hidden: bool,
    placed: bool,
}

impl DrawnSub {
    pub(crate) fn name(&self) -> &PathName {
        &self.name
    }

    /// Whether the sub is written `aux`.
    pub(crate) fn is_hidden(&self) -> bool {
        self.hidden
    }

    /// Whether the sub is written with `at`, so has a placement cell.
    pub(crate) fn is_placed(&self) -> bool {
        self.placed
    }
}

/// What `members`, an instance's own declared members, and `ats`, its
/// subs' placements, say its sets are made from.
pub(crate) fn of(members: &[DeclaredMember], ats: &[DeclaredAt]) -> DrawnMembers {
    let subs = members
        .iter()
        .filter(|member| member.contained() == Some(Contained::Sub))
        .map(|member| DrawnSub {
            name: member.name().clone(),
            hidden: member.is_aux(),
            placed: at_cells::places(ats, member.name()),
        })
        .collect();
    let hidden = members
        .iter()
        .filter(|member| member.is_aux())
        .map(|member| member.name().clone())
        .collect();
    DrawnMembers { subs, hidden }
}

impl DrawnMembers {
    /// An instance with no single sub whose members `hidden` are written
    /// `aux`, for a test of a set's rule that reads no table.
    #[cfg(test)]
    pub(crate) fn hiding(hidden: Vec<PathName>) -> DrawnMembers {
        DrawnMembers {
            subs: Vec::new(),
            hidden,
        }
    }

    /// The single subs, in declaration order.
    pub(crate) fn subs(&self) -> &[DrawnSub] {
        &self.subs
    }

    /// Whether the member `name` is written `aux`.
    pub(crate) fn is_hidden(&self, name: &PathName) -> bool {
        self.hidden.contains(name)
    }

    pub(crate) fn content(&self) -> Hash128 {
        content_of(self)
    }
}
