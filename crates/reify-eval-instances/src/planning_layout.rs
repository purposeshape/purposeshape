//! Where the children of an instance's planning node sit below its
//! `/solves` (PRD solve-on-the-core 5.4 and 15 point 2): a decision node at
//! its unknown's own step, where the unknown's cell reads it; a group's
//! solve and report node at steps keyed by the group's first unknown, which
//! [`step_map`] keeps apart from every other. How an instance is laid out
//! stays this crate's (decision D2), so the solve crate declares these
//! children through these functions and never builds a step itself.

use reify_core::PathStep;
use reify_eval_core::Step;

use crate::constraint_name::UnknownName;
use crate::solve_results::Group;
use crate::step_map;

/// The step of `unknown`'s decision node below `/solves`: its own step
/// below its instance.
///
/// # Panics
///
/// On a name of other than one step: a group lists its instance's own
/// unknowns, each one step below it.
// G-allow: the planning node of reify-eval-solve declares a decision node at it
pub fn decision_step(unknown: &UnknownName) -> Step {
    match unknown.steps() {
        [step] => step.clone(),
        steps => panic!(
            "a group lists its instance's own unknowns, each one step below it, not {steps:?}"
        ),
    }
}

/// The step below its instance of the unknown a path's last step names: a
/// member for a named unknown, `/auto[site]` for one with no name of its
/// own; none for a step that names no unknown.
// G-allow: reify-eval-solve's ReferenceCandidates keeps each list at it, as the test solver's candidates do
pub fn unknown_step(last: &PathStep) -> Option<Step> {
    match last {
        PathStep::Member(name) => Some(step_map::member(name)),
        PathStep::Auto(site) => Some(step_map::auto(site)),
        _ => None,
    }
}

/// The step of `group`'s solve below `/solves`, keyed by its first
/// unknown.
///
/// # Panics
///
/// On a group with no unknown, which the planning node never makes, or as
/// [`decision_step`] does.
// G-allow: the planning node of reify-eval-solve declares a group's solve at it
pub fn solve_step(group: &Group) -> Step {
    step_map::group_solve(&first_step(group))
}

/// The step of `group`'s report node below `/solves`, keyed as its solve
/// is.
///
/// # Panics
///
/// As [`solve_step`] does.
// G-allow: the planning node of reify-eval-solve declares a group's report node at it
pub fn report_step(group: &Group) -> Step {
    step_map::group_report(&first_step(group))
}

fn first_step(group: &Group) -> Step {
    decision_step(
        group
            .unknowns
            .first()
            .expect("a group the planning node makes has a first unknown"),
    )
}

#[cfg(test)]
mod tests {
    use reify_core::{AutoAnchor, AutoSite, AutoSiteSegment, PathName};
    use reify_eval_core::Step;

    use super::{decision_step, report_step, solve_step};
    use crate::constraint_name::UnknownName;
    use crate::solve_results::Group;
    use crate::step_map;

    fn name(text: &str) -> PathName {
        PathName::new(text).expect("a test name is an identifier")
    }

    /// The site of an `auto` filling `len` of the sub `anchor`.
    fn site(anchor: &str) -> AutoSite {
        AutoSite::new(
            AutoAnchor::Member {
                name: name(anchor),
                key: None,
            },
            vec![AutoSiteSegment::Argument(name("len"))],
        )
        .expect("one segment")
    }

    fn unknown(step: Step) -> UnknownName {
        UnknownName::below_owner(vec![step])
    }

    fn group(steps: impl IntoIterator<Item = Step>) -> Group {
        Group {
            unknowns: steps.into_iter().map(unknown).collect(),
        }
    }

    /// A member `x` and a member whose key's text is the site's own text,
    /// which no source writes but which a key shared across spaces would
    /// confuse with the site.
    fn firsts() -> Vec<Step> {
        let site_step = step_map::auto(&site("b"));
        let member_space = step_map::member(&name("x")).space();
        vec![
            step_map::member(&name("x")),
            step_map::member(&name("y")),
            site_step.clone(),
            step_map::auto(&site("c")),
            Step::new(member_space, site_step.key().clone()),
        ]
    }

    /// Every step an instance declares a child at, as `step_map` makes it,
    /// for the names and site above.
    fn instance_steps() -> Vec<Step> {
        let mut steps = vec![
            step_map::defs(),
            step_map::summary(),
            step_map::arguments(),
            step_map::as_value(),
            step_map::problem(),
            step_map::made_list(),
            step_map::open(),
            step_map::solves(),
            step_map::constraint(0),
            step_map::guard(0),
            step_map::braces_constraint(0),
            step_map::braces_guard(0),
            step_map::purpose(0),
            step_map::connect(0),
            step_map::braces_connect(0),
        ];
        for n in ["x", "y", "b", "c"].map(name) {
            steps.extend([
                step_map::member(&n),
                step_map::braces_member(&n),
                step_map::constrained(&n),
                step_map::at(&n),
                step_map::count(&n),
            ]);
        }
        steps.extend(firsts());
        steps
    }

    /// A decision node sits at its unknown's own step below `/solves`,
    /// where the unknown's cell reads it (`declarations::unknown`).
    #[test]
    fn a_decision_sits_at_its_unknown_s_own_step() {
        let x = step_map::member(&name("x"));
        assert_eq!(decision_step(&unknown(x.clone())), x);
        let auto = step_map::auto(&site("b"));
        assert_eq!(decision_step(&unknown(auto.clone())), auto);
    }

    /// A group's solve and report are keyed by its first unknown: groups
    /// whose first unknowns differ never share a step, a member against a
    /// site whose text it shares included, and a later unknown does not
    /// move them.
    #[test]
    fn a_group_s_solve_and_report_are_keyed_by_its_first_unknown() {
        let firsts = firsts();
        for (i, first) in firsts.iter().enumerate() {
            let one = group([first.clone()]);
            let longer = group([first.clone(), step_map::member(&name("z"))]);
            assert_eq!(solve_step(&one), solve_step(&longer), "{first:?}");
            assert_eq!(report_step(&one), report_step(&longer), "{first:?}");
            for other in &firsts[i + 1..] {
                let two = group([other.clone()]);
                assert_ne!(solve_step(&one), solve_step(&two), "{first:?} {other:?}");
                assert_ne!(report_step(&one), report_step(&two), "{first:?} {other:?}");
            }
        }
    }

    /// The solve, the report and the decisions of a group are distinct
    /// steps below `/solves`, and none is a step an instance declares a
    /// child at.
    #[test]
    fn a_group_s_children_are_distinct_and_no_instance_step() {
        let instance = instance_steps();
        for first in firsts() {
            let g = group([first.clone(), step_map::member(&name("w"))]);
            let mut children = vec![solve_step(&g), report_step(&g)];
            children.extend(g.unknowns.iter().map(decision_step));
            for (i, child) in children.iter().enumerate() {
                for other in &children[i + 1..] {
                    assert_ne!(child, other, "{first:?}");
                }
            }
            for planning_only in &children[..2] {
                assert!(
                    !instance.contains(planning_only),
                    "{planning_only:?} is an instance's step"
                );
            }
        }
    }

    #[test]
    #[should_panic(expected = "one step below")]
    fn a_name_of_more_than_one_step_has_no_decision_step() {
        let deep = UnknownName::below_owner(vec![
            step_map::member(&name("b")),
            step_map::member(&name("len")),
        ]);
        decision_step(&deep);
    }

    #[test]
    fn contents_tell_groups_and_names_apart() {
        let x = unknown(step_map::member(&name("x")));
        let y = unknown(step_map::member(&name("y")));
        assert_eq!(x.content(), x.clone().content());
        assert_ne!(x.content(), y.content());
        let xy = group([step_map::member(&name("x")), step_map::member(&name("y"))]);
        let yx = group([step_map::member(&name("y")), step_map::member(&name("x"))]);
        let x_only = group([step_map::member(&name("x"))]);
        assert_eq!(xy.content(), xy.clone().content());
        assert_ne!(xy.content(), yx.content());
        assert_ne!(xy.content(), x_only.content());
    }
}
