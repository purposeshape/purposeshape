//! What a summary answers (PRD 5.4): in four groups, what is violated,
//! what is undetermined with its class, and what failed. The groups are
//! the instance's constraints; everything at or below a purpose instance
//! applied at or below the instance, whatever group it had in the summary
//! it came from, the purpose instance itself where it failed or its
//! presence is undetermined; the built-in verdicts on arguments; and the
//! members that failed, or whose presence is undetermined, each counted
//! once with its class.
//!
//! Each entry is the core steps from the summary's own instance down to
//! what it counts: no path and no binding name, so a summary is equal at
//! every place, and a parent merges a child's by putting one step in
//! front.

use reify_eval_core::{Hash128, Step};

use crate::cause::Class;
use crate::content::content_of;

#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub(crate) struct SummaryResult {
    pub(crate) constraints: Group,
    pub(crate) purposes: Group,
    pub(crate) arguments: Group,
    pub(crate) members: Group,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub(crate) struct Group {
    pub(crate) violated: Vec<Below>,
    pub(crate) undetermined: Vec<(Below, Class)>,
    pub(crate) failed: Vec<Below>,
}

/// The core steps from a summary's own instance to what it counts.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct Below(Vec<Step>);

impl Below {
    /// What is at `step` of the instance itself.
    pub(crate) fn at(step: Step) -> Self {
        Self(vec![step])
    }

    /// The same, seen from the instance that holds this one at `step`.
    fn under(&self, step: &Step) -> Self {
        Self(
            std::iter::once(step.clone())
                .chain(self.0.iter().cloned())
                .collect(),
        )
    }
}

impl SummaryResult {
    /// Adds the entries of `child`, the summary of the instance at `step`,
    /// group for group, each seen from this instance.
    pub(crate) fn with_child(&mut self, step: &Step, child: &SummaryResult) {
        self.constraints.with_child(step, &child.constraints);
        self.purposes.with_child(step, &child.purposes);
        self.arguments.with_child(step, &child.arguments);
        self.members.with_child(step, &child.members);
    }

    /// Adds every entry of `purpose`, the summary of the purpose instance
    /// at `step`, to the purposes group, seen from this instance, whatever
    /// group it had there.
    pub(crate) fn with_purpose(&mut self, step: &Step, purpose: &SummaryResult) {
        for group in [
            &purpose.constraints,
            &purpose.purposes,
            &purpose.arguments,
            &purpose.members,
        ] {
            self.purposes.with_child(step, group);
        }
    }

    pub(crate) fn content(&self) -> Hash128 {
        content_of(self)
    }
}

impl Group {
    fn with_child(&mut self, step: &Step, child: &Group) {
        let under = |below: &Below| below.under(step);
        self.violated.extend(child.violated.iter().map(under));
        self.undetermined.extend(
            child
                .undetermined
                .iter()
                .map(|(below, class)| (under(below), *class)),
        );
        self.failed.extend(child.failed.iter().map(under));
    }
}

#[cfg(test)]
mod tests {
    use reify_eval_core::Step;

    use super::{Below, SummaryResult};
    use crate::cause::Class;
    use crate::step_map;

    #[test]
    fn a_childs_entries_are_merged_group_for_group_below_its_step() {
        let mut child = SummaryResult::default();
        child.constraints.violated.push(Below::at(Step::index(0)));
        child
            .arguments
            .undetermined
            .push((Below::at(Step::named("arguments")), Class::Partial));
        child.members.failed.push(Below::at(Step::named("t")));
        let mut parent = SummaryResult::default();
        parent.members.failed.push(Below::at(Step::named("x")));

        parent.with_child(&Step::named("p"), &child);

        let below_p = |step| Below(vec![Step::named("p"), step]);
        assert_eq!(parent.constraints.violated, [below_p(Step::index(0))]);
        assert_eq!(
            parent.arguments.undetermined,
            [(below_p(Step::named("arguments")), Class::Partial)]
        );
        assert_eq!(
            parent.members.failed,
            [Below::at(Step::named("x")), below_p(Step::named("t"))]
        );
        assert!(parent.purposes.violated.is_empty());
    }

    /// A purpose instance's summary is folded whole into the purposes
    /// group, whatever group each entry had in it (PRD 5.4).
    #[test]
    fn every_entry_of_a_purpose_instance_lands_in_the_purposes_group_below_its_step() {
        let mut child = SummaryResult::default();
        child.constraints.violated.push(Below::at(Step::index(0)));
        child
            .purposes
            .undetermined
            .push((Below::at(Step::named("q")), Class::Other));
        child
            .arguments
            .undetermined
            .push((Below::at(Step::named("arguments")), Class::Partial));
        child.members.failed.push(Below::at(Step::named("t")));
        let mut parent = SummaryResult::default();
        parent.constraints.violated.push(Below::at(Step::index(1)));
        parent.members.failed.push(Below::at(Step::named("x")));
        let before = parent.clone();

        let purpose = step_map::purpose(0);
        parent.with_purpose(&purpose, &child);

        let below = |step| Below(vec![purpose.clone(), step]);
        assert_eq!(parent.purposes.violated, [below(Step::index(0))]);
        assert_eq!(
            parent.purposes.undetermined,
            [
                (below(Step::named("q")), Class::Other),
                (below(Step::named("arguments")), Class::Partial)
            ]
        );
        assert_eq!(parent.purposes.failed, [below(Step::named("t"))]);
        assert_eq!(parent.constraints, before.constraints);
        assert_eq!(parent.arguments, before.arguments);
        assert_eq!(parent.members, before.members);
    }
}
