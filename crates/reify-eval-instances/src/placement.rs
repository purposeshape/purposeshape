//! Where a member of a table is written: the guard tests enclosing it,
//! outermost first. A member written in a group's branch is under the
//! group's guard read as that branch's condition: a `where` block's
//! then-branch under its guard true, its else branch under its guard false,
//! and a match arm under the match's discriminant being one of the arm's
//! variants. A member's own trailing guard is read true.

use reify_eval_source::{Guard, Member, MemberTable};

use crate::guards::GuardTest;
use crate::table_site::TableSite;

/// Where a member is written: the tests of the groups enclosing it,
/// outermost first.
#[derive(Debug, Clone, Default)]
pub(crate) struct Placement {
    pub(crate) tests: Vec<GuardTest>,
}

impl Placement {
    /// The tests a member written here at `site` with `guard` is under:
    /// these, then its own guard true.
    pub(crate) fn under(&self, site: TableSite<'_>, guard: Option<Guard>) -> Vec<GuardTest> {
        self.tests
            .iter()
            .cloned()
            .chain(guard.map(|guard| GuardTest::holding(site.guard_step(guard.index))))
            .collect()
    }

    /// Where the members of the branch `branch` of the group `member`,
    /// written here at `site`, are written: under these tests, then the
    /// group's guard read as the condition the member table gives the
    /// branch.
    ///
    /// # Panics
    ///
    /// If the group has no guard: every group has one, a `where` block's
    /// condition or a match's discriminant.
    pub(crate) fn inside(&self, site: TableSite<'_>, member: &Member, branch: usize) -> Placement {
        let guard = member
            .guard
            .expect("every group has a guard: a where block's condition or a match's discriminant");
        let mut tests = self.tests.clone();
        tests.push(GuardTest {
            guard: site.guard_step(guard.index),
            condition: member.branch_condition(branch),
        });
        Placement { tests }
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

/// Whether any member of `table`, written at `site`, has an objective,
/// walking into branches as [`each_member`] does.
pub(crate) fn writes_objective(table: &MemberTable, site: TableSite<'_>) -> bool {
    let mut writes = false;
    each_member(table, site, &Placement::default(), &mut |member, _| {
        writes |= member.objective.is_some();
    });
    writes
}
