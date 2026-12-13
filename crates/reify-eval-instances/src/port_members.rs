//! The members a port's body writes (PRD 5.2), read in the body's own
//! order with whether each is under a guard, for the port kind that
//! declares them and for its declarer's problem, which refuses rather than
//! list a body's verdict no kind evaluates yet (#11763).

use reify_eval_source::{Member, MemberTable};

use crate::failure::InstanceFailure;

/// What the first member giving a verdict in the port body `cells`
/// answers, which no kind evaluates yet (#11763); `None` where the body
/// writes none. Its declarer's problem is refused with it rather than
/// listed without the verdict.
pub(crate) fn unlisted_verdict(cells: &MemberTable) -> Option<InstanceFailure> {
    let mut found = None;
    each_written(cells, false, &mut |member, under_guard| {
        if found.is_none() && member.kind.gives_verdict() {
            found = Some(no_kind_supplied(member, under_guard));
        }
    });
    found
}

/// Visits each member of `table`, in table order, with whether it is
/// written under a guard: its own, or that of a group whose branch holds
/// it, or `under_guard` for the whole table.
pub(crate) fn each_written<'t>(
    table: &'t MemberTable,
    under_guard: bool,
    visit: &mut impl FnMut(&'t Member, bool),
) {
    for member in table {
        visit(member, under_guard || member.guard.is_some());
        for branch in &member.branches {
            each_written(branch, true, visit);
        }
    }
}

/// What a member of a port body that no kind evaluates answers, under a
/// guard where `under_guard`.
pub(crate) fn no_kind_supplied(member: &Member, under_guard: bool) -> InstanceFailure {
    InstanceFailure::NoKindSupplied {
        member: member.kind,
        under_guard,
    }
}
