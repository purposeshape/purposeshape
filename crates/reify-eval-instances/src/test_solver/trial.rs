//! The test solver's trials (PRD 5.6's starting form), on the public seam
//! of solve-on-the-core 5.1 (β, #11835): one trial per tuple of candidate
//! values, each supposing the owner's present unknowns decided at the
//! tuple's values, walked with [`trial_walk::walk`]. What the walk reads,
//! and in what order, is the walk's; what is the test solver's own is the
//! judgement: [`rejects`].
//!
//! A tuple is taken when no read that depended on what the trial supposes
//! is a verdict not satisfied, a failure, or of undetermined presence; a
//! read that answers absent is skipped. The walk stops at the first read
//! that rejects the tuple, so it makes the reads this walk made before it
//! moved to the seam, in that order (the walk's invariant). Each trial is
//! dropped before the next opens.

use reify_eval_core::Cx;
use reify_ir::Value;

use crate::before_trial::{OwnProblem, OwnUnknown};
use crate::constraint_name::ConstraintName;
use crate::core_seam::Trial;
use crate::decision::{Decision, Supposed};
use crate::trial_walk::{self, Fate, Reading, Seen};

/// The first of `tuples` whose walk no read stopped, each tuple supposing
/// each of `unknowns` decided at its value at that position; where none
/// was taken, the constraints whose verdicts turned a tuple down, each
/// once, in the order first read.
pub(super) async fn first_holding(
    cx: &Cx,
    owner: &OwnProblem,
    unknowns: &[OwnUnknown<'_>],
    tuples: Vec<Vec<Value>>,
) -> Result<Vec<Value>, Vec<ConstraintName>> {
    let mut turned_down: Vec<ConstraintName> = Vec::new();
    for tuple in tuples {
        let trial = Trial::supposing(
            cx,
            unknowns.iter().zip(&tuple).map(|(unknown, value)| {
                (
                    *unknown,
                    Supposed::Decision(Decision::decided(value.clone())),
                )
            }),
        );
        let walked = trial_walk::walk(&trial, owner, rejects).await;
        if !walked.stopped() {
            return Ok(tuple);
        }
        if let Some(Reading::Verdict(verdict)) = walked.readings().last()
            && !turned_down.contains(&verdict.constraint)
        {
            turned_down.push(verdict.constraint.clone());
        }
    }
    Err(turned_down)
}

/// Whether `reading` turns the trial's tuple down: it depended on what the
/// trial supposes, and it is a verdict not satisfied, or a read that
/// failed or whose presence is undetermined. Absent never does.
fn rejects(reading: &Reading) -> bool {
    match reading {
        Reading::Verdict(verdict) => {
            verdict.depended && !matches!(verdict.seen, Seen::Satisfied | Seen::Absent)
        }
        Reading::Structure(read) => {
            read.depended && matches!(read.fate, Fate::PresenceUndetermined(_) | Fate::Failed)
        }
    }
}
