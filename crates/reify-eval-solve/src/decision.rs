//! An unknown's decision node (docs/prds/solve-on-the-core.md section
//! 5.4), declared by the planning node at the unknown's own step, where the
//! unknown's cell reads it. It reads its group's solve and passes on the
//! decision the solve's result names for its unknown, absent where it
//! names none (an unknown left out under a guard that does not hold). A
//! solve's own failure, a cycle included, it answers as its own, so the
//! unknown answers its solve's failure; any other blocks it.

use reify_eval_core::{
    Binding, Cx, Declaration, Hash128, Input, Kind, KindId, Produced, Ref, Step,
};
use reify_eval_instances::{Decision, SolveResult, UnknownName};

use crate::core_seam::{self, Read};
use crate::kind_ids;

/// The binding naming the node's group's solve.
const SOLVE: &str = "solve";
/// The binding holding the node's unknown.
const UNKNOWN: &str = "unknown";

/// The decision node of `unknown`, whose group's solve is at `solve` below
/// the planning node, as the planning node declares it.
pub(crate) fn declared(solve: Step, unknown: &UnknownName) -> Declaration {
    Declaration::new(kind_ids::DECISION)
        .bind(SOLVE, Binding::Declarer(vec![solve]))
        .bind(
            UNKNOWN,
            Binding::Constant(Input::of(unknown.clone(), unknown.content())),
        )
}

pub(crate) struct DecisionKind;

impl Kind for DecisionKind {
    type Out = Decision;
    const ID: KindId = kind_ids::DECISION;
    const VERSION: u32 = 2;

    async fn run(cx: &Cx) -> Produced<Decision> {
        let unknown = match core_seam::constant::<UnknownName, Decision>(cx, UNKNOWN).await {
            Ok(unknown) => unknown,
            Err(answered) => return answered,
        };
        let solve = Ref::binding(SOLVE);
        match core_seam::read::<SolveResult>(cx, &solve).await {
            Read::Value(result) => result
                .decisions
                .iter()
                .find(|(decided, _)| *decided == *unknown)
                .map_or_else(core_seam::absent, |(_, decision)| {
                    core_seam::value(decision.clone())
                }),
            Read::Absent => core_seam::absent(),
            Read::Cycle => core_seam::cycle(),
            Read::SolvesOwn(failure) => core_seam::shared(failure),
            Read::Failed => core_seam::blocked_by(solve),
        }
    }

    fn content(out: &Decision) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(out: &Decision) -> u64 {
        u64::try_from(std::mem::size_of_val(out)).unwrap_or(u64::MAX)
    }
}
