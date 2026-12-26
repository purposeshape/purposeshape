//! The kind at an instance's `solves`, the planning node
//! (docs/prds/solve-on-the-core.md section 5.4). It reads its instance's
//! problem and nothing else, and answers the groups its unknowns fall into,
//! one per group of the problem's relation, in its order. For each group it
//! declares the group's solve and report node, and for each unknown its
//! decision node, where the instance crate's `planning_layout` places them:
//! a decision node at its unknown's own step, where the unknown's cell
//! reads it. A failed problem blocks it.

use reify_eval_core::{Cx, Declaration, Hash128, Kind, KindId, Produced, Step};
use reify_eval_instances::before_trial::{self, OwnProblem};
use reify_eval_instances::planning_layout::{decision_step, report_step, solve_step};
use reify_eval_instances::{Group, Planning};

use crate::{core_seam, decision, kind_ids, report, solve};

pub(crate) struct PlanningKind;

impl Kind for PlanningKind {
    type Out = Planning;
    const ID: KindId = kind_ids::PLANNING;
    const VERSION: u32 = 5;

    async fn run(cx: &Cx) -> Produced<Planning> {
        match before_trial::problem(cx).await {
            Ok(problem) => core_seam::value(planning_of(&problem)),
            Err(failed) => core_seam::blocked_by(failed.at().clone()),
        }
    }

    fn content(out: &Planning) -> Option<Hash128> {
        Some(out.content())
    }

    fn declares(out: &Planning, step: &Step) -> Option<Declaration> {
        out.groups.iter().find_map(|group| declared_in(group, step))
    }

    fn steps(out: &Planning) -> impl Iterator<Item = Step> {
        out.groups.iter().flat_map(|group| {
            [solve_step(group), report_step(group)]
                .into_iter()
                .chain(group.unknowns.iter().map(decision_step))
        })
    }

    fn size(out: &Planning) -> u64 {
        let unknowns: usize = out
            .groups
            .iter()
            .map(|group| std::mem::size_of_val(group.unknowns.as_slice()))
            .sum();
        let bytes =
            std::mem::size_of_val(out) + std::mem::size_of_val(out.groups.as_slice()) + unknowns;
        u64::try_from(bytes).unwrap_or(u64::MAX)
    }
}

/// One group per group of the problem's relation, in its order.
fn planning_of(problem: &OwnProblem) -> Planning {
    Planning {
        groups: problem
            .relation()
            .groups
            .iter()
            .map(|group| Group {
                unknowns: group.unknowns.clone(),
            })
            .collect(),
    }
}

/// The child of `group` at `step`: its solve, its report node, or one of
/// its unknowns' decision nodes; none for a step of no child of it.
fn declared_in(group: &Group, step: &Step) -> Option<Declaration> {
    let solve_at = solve_step(group);
    if *step == solve_at {
        return Some(solve::declared(group));
    }
    if *step == report_step(group) {
        return Some(report::declared(solve_at, group));
    }
    group
        .unknowns
        .iter()
        .find(|unknown| decision_step(unknown) == *step)
        .map(|unknown| decision::declared(solve_at, unknown))
}
