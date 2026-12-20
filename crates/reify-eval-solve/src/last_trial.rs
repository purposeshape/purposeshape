//! The last trial (docs/prds/solve-on-the-core.md section 5.5 step 6):
//! before it answers, a solve runs one trial supposing every present
//! unknown of its group with exactly the content its cell will hold, so
//! that the final state finds its work (contract section 6). Each part all
//! of whose unknowns are decided is judged by acceptance under it.

use reify_eval_core::Cx;
use reify_eval_instances::before_trial::{OwnProblem, OwnUnknown};
use reify_eval_instances::{Decision, Supposed, UnknownName};

use crate::acceptance::{self, Judgement};
use crate::trials;

/// The last trial of a group whose present unknowns, in its order, are
/// `present`, each decided as `decided` says, judged for each part of
/// `parts` all of whose unknowns are decided: each such part's index and
/// its judgement.
pub(crate) async fn run(
    cx: &Cx,
    problem: &OwnProblem,
    present: &[UnknownName],
    decided: &[(UnknownName, Decision)],
    parts: &[Vec<UnknownName>],
) -> Vec<(usize, Judgement)> {
    let decision_of = |unknown: &UnknownName| {
        decided
            .iter()
            .find(|(named, _)| named == unknown)
            .map(|(_, decision)| decision.clone())
            .expect("the last trial supposes only unknowns the solve answered")
    };
    let pairs = present
        .iter()
        .map(|unknown| (unknown.clone(), Supposed::Decision(decision_of(unknown))))
        .collect();
    let trial = trials::open(cx, problem, pairs);
    let mut judged = Vec::new();
    for (at, part) in parts.iter().enumerate() {
        let all_decided = part
            .iter()
            .all(|unknown| matches!(decision_of(unknown), Decision::Decided(_)));
        if !all_decided {
            continue;
        }
        let own: Vec<OwnUnknown<'_>> = part
            .iter()
            .map(|name| trials::own_unknown(problem, name))
            .collect();
        judged.push((at, acceptance::judge(&trial, problem, &own).await));
    }
    judged
}
