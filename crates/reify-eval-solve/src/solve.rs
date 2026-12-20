//! A group's solve (docs/prds/solve-on-the-core.md sections 5.4 and 5.5),
//! declared by the planning node, bound its instance and writer, passed on,
//! and its group as a constant. As leaf δ (#11839) builds it, it reads its
//! problem and answers "not built yet" for the kind of problem its group
//! is ([`unbuilt_kinds`]), or for the solve itself where its group is of
//! no kind of its own, naming leaf ε₂ (#11840), which builds its body. A
//! failed problem blocks it.

use reify_eval_core::{Binding, Cx, Declaration, Hash128, Input, Kind, KindId, Produced, Ref};
use reify_eval_instances::before_trial::{self, INSTANCE, OwnProblem, WRITER};
use reify_eval_instances::{Group, SolveResult, UnbuiltSolve};

use crate::unbuilt_kinds::{self, GroupMember};
use crate::{core_seam, kind_ids};

/// The binding holding the solve's group.
const GROUP: &str = "group";

/// The solve of `group`, as the planning node declares it.
pub(crate) fn declared(group: &Group) -> Declaration {
    let passed = |name: &str| Binding::Passed(Ref::binding(name));
    Declaration::new(kind_ids::SOLVE)
        .bind(INSTANCE, passed(INSTANCE))
        .bind(WRITER, passed(WRITER))
        .bind(
            GROUP,
            Binding::Constant(Input::of(group.clone(), group.content())),
        )
}

pub(crate) struct SolveKind;

impl Kind for SolveKind {
    type Out = SolveResult;
    const ID: KindId = kind_ids::SOLVE;
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<SolveResult> {
        let group = match core_seam::constant::<Group, SolveResult>(cx, GROUP).await {
            Ok(group) => group,
            Err(answered) => return answered,
        };
        let problem = match before_trial::problem(cx).await {
            Ok(problem) => problem,
            Err(failed) => return core_seam::blocked_by(failed.at().clone()),
        };
        let kind = unbuilt_kinds::unbuilt(&members(&group, &problem));
        core_seam::not_built_yet(Self::ID, kind.unwrap_or(UnbuiltSolve::Solve))
    }

    fn content(out: &SolveResult) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(out: &SolveResult) -> u64 {
        let bytes = std::mem::size_of_val(out) + std::mem::size_of_val(out.decisions.as_slice());
        u64::try_from(bytes).unwrap_or(u64::MAX)
    }
}

/// The facts that decide the kind of `group`, one per unknown: whether the
/// problem's relation marks it, and whether it is a pose.
fn members(group: &Group, problem: &OwnProblem) -> Vec<GroupMember> {
    let relation = problem.relation();
    let marked = group
        .unknowns
        .first()
        .and_then(|first| relation.group_of(first))
        .map_or(&[][..], |related| related.marked.as_slice());
    group
        .unknowns
        .iter()
        .map(|unknown| GroupMember {
            marked: marked.contains(unknown),
            pose: problem
                .unknowns()
                .any(|own| own.name() == *unknown && own.placement().is_some()),
        })
        .collect()
}

#[cfg(test)]
mod tests;
