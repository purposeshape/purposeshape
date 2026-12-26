//! The check rule (PRD solve-on-the-core 5.8, the class paragraph; leaf η
//! #11843): what `check` answers for a design from its summary. Anything
//! violated, failed, undetermined of class other, or undecided for a reason
//! of class other fails it; else anything undetermined or undecided, all of
//! class partial, passes it only with the flag for a partial design; else
//! it passes. An unknown a solve decided nothing for is read here in its own
//! right, so one that nothing reads still fails the check (scenario I4).
//!
//! It is the one home of the rule: the corpus runner's `check` rows compare
//! with it, and the session layer's `check` is to read it too.

use crate::cause::Class;
use crate::host::{GroupCounts, SummaryAnswer};

/// What `check` answers for a design.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Check {
    Passes,
    /// Everything undetermined or undecided is so only for a cause of class
    /// partial: the design passes with the flag for a partial design.
    PassesWithPartialFlag,
    Fails,
}

impl SummaryAnswer {
    /// What `check` answers for the design this is the summary of.
    // G-allow: the corpus runner compares its `check` rows with it (PRD solve-on-the-core 12.1 rule 9), and the session layer's `check` (#10551) will
    pub fn check(&self) -> Check {
        let groups = [
            self.constraints,
            self.purposes,
            self.arguments,
            self.members,
        ];
        let any = |of: fn(&GroupCounts) -> u32| groups.iter().any(|group| of(group) > 0);
        let undecided_of = |class| self.undecided.iter().any(|u| u.class == class);
        if any(|group| group.violated)
            || any(|group| group.failed)
            || any(|group| group.undetermined_other)
            || undecided_of(Class::Other)
        {
            Check::Fails
        } else if any(|group| group.undetermined_partial) || undecided_of(Class::Partial) {
            Check::PassesWithPartialFlag
        } else {
            Check::Passes
        }
    }
}

#[cfg(test)]
mod tests {
    use reify_core::{PathName, PathStep};

    use super::Check;
    use crate::cause::Class;
    use crate::host::{GroupCounts, ReasonAnswer, SummaryAnswer, UndecidedAnswer};

    const NONE: GroupCounts = GroupCounts {
        violated: 0,
        undetermined_partial: 0,
        undetermined_other: 0,
        failed: 0,
    };

    fn empty() -> SummaryAnswer {
        SummaryAnswer {
            constraints: NONE,
            purposes: NONE,
            arguments: NONE,
            members: NONE,
            undecided: Vec::new(),
            failed: Vec::new(),
        }
    }

    fn undecided(class: Class) -> UndecidedAnswer {
        UndecidedAnswer {
            at: vec![PathStep::Member(
                PathName::new("x").expect("a test name is a name"),
            )],
            reason: ReasonAnswer::PresenceUndetermined {
                guard: vec![PathStep::Guard(0)],
                class,
                cause: Vec::new(),
            },
            class,
        }
    }

    #[test]
    fn a_summary_with_nothing_counted_passes() {
        assert_eq!(empty().check(), Check::Passes);
    }

    /// Violated, failed and undetermined of class other each fail the
    /// check in any group; undetermined of class partial alone passes with
    /// the flag.
    #[test]
    fn each_count_fails_the_check_but_partial_alone() {
        let one = |group: fn(&mut SummaryAnswer) -> &mut GroupCounts,
                   count: fn(&mut GroupCounts) -> &mut u32| {
            let mut summary = empty();
            *count(group(&mut summary)) = 1;
            summary.check()
        };
        let groups: [fn(&mut SummaryAnswer) -> &mut GroupCounts; 4] = [
            |s| &mut s.constraints,
            |s| &mut s.purposes,
            |s| &mut s.arguments,
            |s| &mut s.members,
        ];
        for group in groups {
            assert_eq!(one(group, |g| &mut g.violated), Check::Fails);
            assert_eq!(one(group, |g| &mut g.failed), Check::Fails);
            assert_eq!(one(group, |g| &mut g.undetermined_other), Check::Fails);
            assert_eq!(
                one(group, |g| &mut g.undetermined_partial),
                Check::PassesWithPartialFlag
            );
        }
    }

    /// An undecided unknown is read in its own right, though nothing counts
    /// it: of class other it fails the check, of class partial it passes
    /// with the flag, and with anything failing beside it the check fails.
    #[test]
    fn an_undecided_unknown_fails_the_check_unless_its_cause_is_partial() {
        let mut other = empty();
        other.undecided.push(undecided(Class::Other));
        assert_eq!(other.check(), Check::Fails);
        let mut partial = empty();
        partial.undecided.push(undecided(Class::Partial));
        assert_eq!(partial.check(), Check::PassesWithPartialFlag);
        partial.members.failed = 1;
        assert_eq!(partial.check(), Check::Fails);
    }
}
