//! The test solver's trials: one view per tuple of candidate values, each
//! supposing the present unknowns to hold the tuple's values, through which
//! the owner's constraints are read. A tuple is taken when no read that
//! depended on what the view supposes is violated, undetermined (its
//! presence included) or failed; a read that answers absent is skipped.
//! Each view is dropped before the next opens.

use reify_eval_core::{Cx, Ref, Step};
use reify_ir::Value;

use crate::core_seam::{Read, Trial};
use crate::declarations::INSTANCE;
use crate::verdict::{Verdict, VerdictState};

/// The ref of the node at `steps` below the solve's instance.
pub(super) fn below_instance<'a>(steps: impl IntoIterator<Item = &'a Step>) -> Ref {
    steps
        .into_iter()
        .fold(Ref::binding(INSTANCE), |at, step| at.step(step.clone()))
}

/// The first of `tuples` under which the constraints at `constraints` all
/// hold, each tuple supposing the unknown at each of `unknowns` to hold its
/// value at that position; none where none does.
pub(super) async fn first_holding(
    cx: &Cx,
    unknowns: &[Step],
    constraints: &[Step],
    tuples: Vec<Vec<Value>>,
) -> Option<Vec<Value>> {
    for tuple in tuples {
        if holds(cx, unknowns, constraints, &tuple).await {
            return Some(tuple);
        }
    }
    None
}

async fn holds(cx: &Cx, unknowns: &[Step], constraints: &[Step], tuple: &[Value]) -> bool {
    let trial = Trial::supposing(
        cx,
        unknowns
            .iter()
            .zip(tuple)
            .map(|(step, value)| (below_instance([step]), value.clone())),
    );
    for constraint in constraints {
        let (read, depended) = trial.read::<Verdict>(&below_instance([constraint])).await;
        if depended && !passes(&read) {
            return false;
        }
    }
    true
}

/// Whether a verdict read through a trial lets its tuple be taken.
fn passes(read: &Read<Verdict>) -> bool {
    match read {
        Read::Value(verdict) => verdict.state == VerdictState::Satisfied,
        Read::Absent => true,
        Read::PresenceUndetermined(_) | Read::Failed => false,
    }
}
