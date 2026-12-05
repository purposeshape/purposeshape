//! Where a member of a table is written: the guard cells enclosing it,
//! outermost first, and whether that is at or below an alternative.

use reify_eval_core::Step;
use reify_eval_source::{Guard, Member, MemberKind, MemberTable};

use crate::table_site::TableSite;

/// Where a member is written: the guard cells enclosing it, outermost
/// first, and whether that is at or below an else branch or a match arm,
/// which θ₂ (#10648) evaluates; no guard of an alternative is among them.
#[derive(Debug, Clone, Default)]
pub(crate) struct Placement {
    pub(crate) guards: Vec<Step>,
    pub(crate) in_alternative: bool,
}

impl Placement {
    /// The guard cells a member written here at `site` with `guard` is
    /// under: these, then its own, which an alternative's member does not
    /// add.
    pub(crate) fn under(&self, site: TableSite<'_>, guard: Option<Guard>) -> Vec<Step> {
        let own = guard.filter(|_| !self.in_alternative);
        self.guards
            .iter()
            .cloned()
            .chain(own.map(|guard| site.guard_step(guard.index)))
            .collect()
    }

    /// Where the members of the branch `branch` of the group `member`,
    /// written here at `site`, are written: in an alternative where the
    /// member table says the branch is one, else under the group's guard.
    pub(crate) fn inside(&self, site: TableSite<'_>, member: &Member, branch: usize) -> Placement {
        if member.branch_is_alternative(branch) {
            Placement {
                guards: self.guards.clone(),
                in_alternative: true,
            }
        } else {
            Placement {
                guards: self.under(site, member.guard),
                in_alternative: self.in_alternative,
            }
        }
    }

    /// Whether `member`, written here, is under any guard or in an
    /// alternative.
    pub(crate) fn is_guarded(&self, member: &Member) -> bool {
        self.in_alternative || member.guard.is_some() || !self.guards.is_empty()
    }
}

/// Visits each member of `table`, written at `site`, in table order, with
/// where it is written, walking into branches.
pub(crate) fn each_member<'t>(
    table: &'t MemberTable,
    site: TableSite<'_>,
    placement: &Placement,
    visit: &mut impl FnMut(&'t Member, &Placement),
) {
    for member in table {
        visit(member, placement);
        for (at, branch) in member.branches.iter().enumerate() {
            each_member(branch, site, &placement.inside(site, member, at), visit);
        }
    }
}

/// Whether a member of kind `kind` gives a verdict, and so is numbered
/// among an instance's constraints; a count constraint gives its
/// collection's count instead.
pub(crate) fn gives_verdict(kind: MemberKind) -> bool {
    matches!(
        kind,
        MemberKind::Constraint
            | MemberKind::AppliedConstraintDefinition
            | MemberKind::ForallConstraint
    )
}
